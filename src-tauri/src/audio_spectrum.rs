//! Loopback spectrum meter for the island equalizer.
//!
//! `IAudioMeterInformation` only reports one overall peak, so every bar used to
//! move with the same value. This module opens the default render endpoint in
//! WASAPI loopback mode, runs a small FFT over the newest samples and folds the
//! bins into log-spaced bands. The island mirrors them on screen: cymbals and
//! treble on the left, vocals in the middle, bass on the right, instead of a
//! single global bounce. This module emits bands low → high; the mirroring is
//! done by the frontend.
//!
//! Capture is best-effort: exclusive-mode output, disabled devices and some
//! virtual drivers do not allow loopback. The caller falls back to the plain
//! peak meter when this returns an error.

#![cfg(windows)]

use std::f32::consts::PI;
use std::slice;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
    MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoTaskMemFree, CLSCTX_ALL,
};

/// Number of log-spaced visual bands. Keep in sync with the island CSS.
/// 72 narrow bands leave room for more detail than the old 48 wide bars.
pub const BANDS: usize = 72;

// 4096 samples at 44.1/48 kHz give ~11 ms per bin: enough to separate a kick
// from the bass line instead of folding both into the same wide bar.
const FFT_SIZE: usize = 4096;
const SAMPLE_POLL: Duration = Duration::from_millis(8);
const EMIT_INTERVAL: Duration = Duration::from_millis(33);
const SILENCE_AFTER: Duration = Duration::from_millis(320);
const MIN_FREQ: f32 = 40.0;
const MAX_FREQ: f32 = 16000.0;
const MIN_DB: f32 = -82.0;
const MAX_DB: f32 = -10.0;
/// Warp the log-spaced bands toward the low end. The old perfectly-log
/// mapping spent only a handful of bars below 100 Hz, which is exactly where
/// a kick drum lives; this gives bass and vocals more visual width.
const BAND_WARP: f32 = 1.22;
/// High bands carry much less energy than bass in normal music. A gentle tilt
/// keeps cymbals visible without letting the treble push the low end flat.
const HIGH_TILT_DB: f32 = 5.0;
const BASS_BOOST_DB: f32 = 6.5;
const VOCAL_BOOST_DB: f32 = 3.0;

#[derive(Clone, Copy)]
enum SampleFormat {
    F32,
    I16,
    I32,
    I24,
}

/// Captures the render endpoint until COM/WASAPI reports an error. Returns
/// `Err` when loopback is not available so the caller can fall back.
pub fn run(app: &AppHandle) -> Result<(), String> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|error| format!("device enumerator: {error}"))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .map_err(|error| format!("default render endpoint: {error}"))?;
        let client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|error| format!("audio client: {error}"))?;

        let mix_ptr = client
            .GetMixFormat()
            .map_err(|error| format!("mix format: {error}"))?;
        let mix = *mix_ptr;
        let format = sample_format(mix_ptr, &mix)?;
        let channels = mix.nChannels.max(1) as usize;
        let sample_rate = mix.nSamplesPerSec.max(8000) as f32;

        let initialized = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            0,
            0,
            mix_ptr,
            None,
        );
        CoTaskMemFree(Some(mix_ptr as *const _));
        initialized.map_err(|error| format!("loopback initialize: {error}"))?;

        let capture: IAudioCaptureClient = client
            .GetService()
            .map_err(|error| format!("capture client: {error}"))?;
        client
            .Start()
            .map_err(|error| format!("start capture: {error}"))?;

        let mut samples: Vec<f32> = Vec::with_capacity(FFT_SIZE * 4);
        let mut smoothed = [0.0f32; BANDS];
        let mut last_emit = Instant::now() - EMIT_INTERVAL;
        let mut last_packet = Instant::now();
        let mut had_energy = false;
        let mut silent_poll = false;

        loop {
            let mut packet_frames = capture
                .GetNextPacketSize()
                .map_err(|error| format!("next packet: {error}"))?;

            while packet_frames > 0 {
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut frames = 0u32;
                let mut flags = 0u32;
                capture
                    .GetBuffer(
                        &mut data,
                        &mut frames,
                        &mut flags,
                        None,
                        None,
                    )
                    .map_err(|error| format!("capture buffer: {error}"))?;

                if frames > 0 {
                    last_packet = Instant::now();
                    if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                        push_silence(&mut samples, frames as usize, channels);
                    } else {
                        push_frames(&mut samples, data, frames as usize, channels, format);
                    }
                }

                capture
                    .ReleaseBuffer(frames)
                    .map_err(|error| format!("release buffer: {error}"))?;
                packet_frames = capture
                    .GetNextPacketSize()
                    .map_err(|error| format!("next packet: {error}"))?;
            }

            // Keep only a few FFT windows around; the analyser always looks at
            // the newest one. This bounds memory when a device runs for hours.
            if samples.len() > FFT_SIZE * 4 {
                let keep_from = samples.len() - FFT_SIZE * 2;
                samples.drain(0..keep_from);
            }

            if last_emit.elapsed() >= EMIT_INTERVAL {
                let silent = last_packet.elapsed() >= SILENCE_AFTER;
                let target = if silent || samples.len() < FFT_SIZE {
                    [0.0f32; BANDS]
                } else {
                    compute_bands(&samples, sample_rate)
                };
                let peak = if silent { 0.0 } else { peak_of_recent(&samples) };
                smooth_towards(&mut smoothed, &target);
                let has_energy = peak > 0.0005
                    || smoothed.iter().any(|value| *value > 0.001);
                // Do not push 30 identical zero payloads per second over IPC
                // while no audio is playing. One final zero frame lets the
                // frontend stop its meter; after that the thread idles.
                if has_energy || had_energy {
                    let payload = serde_json::json!({
                        "bands": smoothed
                            .iter()
                            .map(|value| (value * 1000.0).round() / 1000.0)
                            .collect::<Vec<f32>>(),
                        "peak": (peak * 1000.0).round() / 1000.0,
                    });
                    let _ = app.emit_to("main", "aura://audio-spectrum", payload);
                    had_energy = has_energy;
                }
                silent_poll = !has_energy;
                last_emit = Instant::now();
            }

            // Poll the shared-mode loopback buffer frequently while audio is
            // live so capture never overruns. When everything is silent, a
            // 40 ms wake-up is enough and cuts 125 wakeups/s to 25.
            std::thread::sleep(if silent_poll {
                Duration::from_millis(40)
            } else {
                SAMPLE_POLL
            });
        }
    }
}

unsafe fn sample_format(
    mix_ptr: *const WAVEFORMATEX,
    mix: &WAVEFORMATEX,
) -> Result<SampleFormat, String> {
    let format_tag = mix.wFormatTag;
    let bits = mix.wBitsPerSample;
    let tag = if format_tag == 0xFFFE {
        // WAVE_FORMAT_EXTENSIBLE: the real tag lives in the SubFormat GUID.
        let extended = (mix_ptr as *const WAVEFORMATEXTENSIBLE).read_unaligned();
        extended.SubFormat.data1 as u16
    } else {
        format_tag
    };

    match (tag, bits) {
        (3, 32) => Ok(SampleFormat::F32),
        (1, 16) => Ok(SampleFormat::I16),
        (1, 24) => Ok(SampleFormat::I24),
        (1, 32) => Ok(SampleFormat::I32),
        _ => Err(format!(
            "unsupported mix format tag {tag}, {bits} bits"
        )),
    }
}

unsafe fn push_silence(samples: &mut Vec<f32>, frames: usize, _channels: usize) {
    samples.resize(samples.len() + frames, 0.0);
}

unsafe fn push_frames(
    samples: &mut Vec<f32>,
    data: *const u8,
    frames: usize,
    channels: usize,
    format: SampleFormat,
) {
    match format {
        SampleFormat::F32 => {
            let values = slice::from_raw_parts(data as *const f32, frames * channels);
            for frame in values.chunks_exact(channels) {
                let mono = frame.iter().sum::<f32>() / channels as f32;
                samples.push(mono);
            }
        }
        SampleFormat::I16 => {
            let values = slice::from_raw_parts(data as *const i16, frames * channels);
            for frame in values.chunks_exact(channels) {
                let mono = frame.iter().map(|value| *value as f32).sum::<f32>()
                    / channels as f32
                    / 32768.0;
                samples.push(mono);
            }
        }
        SampleFormat::I32 => {
            let values = slice::from_raw_parts(data as *const i32, frames * channels);
            for frame in values.chunks_exact(channels) {
                let mono = frame.iter().map(|value| *value as f32).sum::<f32>()
                    / channels as f32
                    / 2147483648.0;
                samples.push(mono);
            }
        }
        SampleFormat::I24 => {
            for frame in 0..frames {
                let mut sum = 0.0f32;
                for channel in 0..channels {
                    let offset = (frame * channels + channel) * 3;
                    let low = *data.add(offset) as i32;
                    let mid = *data.add(offset + 1) as i32;
                    let high = *(data.add(offset + 2) as *const i8) as i32;
                    let value = low | (mid << 8) | (high << 16);
                    sum += value as f32;
                }
                samples.push(sum / channels as f32 / 8388608.0);
            }
        }
    }
}

fn peak_of_recent(samples: &[f32]) -> f32 {
    let start = samples.len().saturating_sub(FFT_SIZE);
    samples[start..]
        .iter()
        .fold(0.0f32, |peak, value| peak.max(value.abs()))
        .clamp(0.0, 1.0)
}

fn compute_bands(samples: &[f32], sample_rate: f32) -> [f32; BANDS] {
    let start = samples.len() - FFT_SIZE;
    let window = &samples[start..];

    let mut real = vec![0.0f32; FFT_SIZE];
    let mut imag = vec![0.0f32; FFT_SIZE];
    for (index, value) in window.iter().enumerate() {
        // Hann window: reduces the sidelobes that a hard cut would smear
        // across neighbouring bands.
        let weight = 0.5 - 0.5 * (2.0 * PI * index as f32 / (FFT_SIZE - 1) as f32).cos();
        real[index] = value * weight;
    }
    fft(&mut real, &mut imag);

    let half = FFT_SIZE / 2;
    let bin_hz = sample_rate / FFT_SIZE as f32;
    let mut magnitudes = vec![0.0f32; half];
    for (index, magnitude) in magnitudes.iter_mut().enumerate() {
        let re = real[index];
        let im = imag[index];
        // Normalise so a full-scale sine peaks near 1.0 after the Hann gain.
        *magnitude = (re * re + im * im).sqrt() * 4.0 / FFT_SIZE as f32;
    }

    let ratio = (MAX_FREQ / MIN_FREQ).ln();
    let mut bands = [0.0f32; BANDS];
    for (band, out) in bands.iter_mut().enumerate() {
        let low_ratio = band as f32 / BANDS as f32;
        let high_ratio = (band + 1) as f32 / BANDS as f32;
        let low_hz = MIN_FREQ * (low_ratio.powf(BAND_WARP) * ratio).exp();
        let high_hz = MIN_FREQ * (high_ratio.powf(BAND_WARP) * ratio).exp();
        let low_bin = ((low_hz / bin_hz).floor() as usize).clamp(1, half - 1);
        let high_bin = ((high_hz / bin_hz).ceil() as usize).clamp(low_bin + 1, half);
        let energy = magnitudes[low_bin..high_bin]
            .iter()
            .map(|value| value * value)
            .sum::<f32>()
            / (high_bin - low_bin) as f32;
        let center_hz = (low_hz * high_hz).sqrt();
        // Kick/bass shelf. Tapered below 200 Hz so the boost does not turn the
        // lower mids muddy.
        let bass_boost = if center_hz < 200.0 {
            BASS_BOOST_DB * (1.0 - center_hz / 200.0).powf(0.7)
        } else {
            0.0
        };
        // Presence lift around 1.1 kHz: this is the range that makes a lead
        // vocal read as a separate moving band instead of part of the mix.
        let vocal_boost = VOCAL_BOOST_DB
            * (-((center_hz / 1100.0).ln() / 0.75).powi(2)).exp();
        let db = 20.0 * (energy.sqrt() + 1e-9).log10()
            + HIGH_TILT_DB * low_ratio
            + bass_boost
            + vocal_boost;
        let normalized = ((db - MIN_DB) / (MAX_DB - MIN_DB)).clamp(0.0, 1.0);
        // Keep the native curve close to linear; the frontend applies the
        // final contrast per bar, and the wider dB window leaves drum hits
        // room to travel instead of pinning every bar at the ceiling.
        *out = normalized.powf(0.95);
    }
    bands
}

fn smooth_towards(current: &mut [f32; BANDS], target: &[f32; BANDS]) {
    for (index, (current, target)) in current.iter_mut().zip(target.iter()).enumerate() {
        let position = index as f32 / (BANDS - 1) as f32;
        // Bass punches: hit fast, release quickly. Vocals need a little more
        // smoothing; treble stays liquid so cymbals shimmer rather than jitter.
        let (attack, release) = if position < 0.32 {
            (0.86, 0.28)
        } else if position < 0.74 {
            (0.70, 0.19)
        } else {
            (0.56, 0.13)
        };
        let coefficient = if *target > *current { attack } else { release };
        *current += (*target - *current) * coefficient;
        if *current < 0.004 {
            *current = 0.0;
        }
    }
}

/// Iterative radix-2 Cooley–Tukey FFT. 1024 butterflies is tiny for a desktop
/// app updating 25 times a second, and avoids pulling in an FFT crate.
fn fft(real: &mut [f32], imag: &mut [f32]) {
    let size = real.len();
    if size <= 1 {
        return;
    }

    let mut reversed = 0usize;
    for index in 1..size {
        let mut bit = size >> 1;
        while reversed & bit != 0 {
            reversed ^= bit;
            bit >>= 1;
        }
        reversed ^= bit;
        if index < reversed {
            real.swap(index, reversed);
            imag.swap(index, reversed);
        }
    }

    let mut length = 2usize;
    while length <= size {
        let angle = -2.0 * PI / length as f32;
        let step_real = angle.cos();
        let step_imag = angle.sin();
        let half = length / 2;
        for start in (0..size).step_by(length) {
            let mut twiddle_real = 1.0f32;
            let mut twiddle_imag = 0.0f32;
            for offset in 0..half {
                let even = start + offset;
                let odd = even + half;
                let odd_real = real[odd] * twiddle_real - imag[odd] * twiddle_imag;
                let odd_imag = real[odd] * twiddle_imag + imag[odd] * twiddle_real;
                let even_real = real[even];
                let even_imag = imag[even];
                real[even] = even_real + odd_real;
                imag[even] = even_imag + odd_imag;
                real[odd] = even_real - odd_real;
                imag[odd] = even_imag - odd_imag;
                let next_real = twiddle_real * step_real - twiddle_imag * step_imag;
                twiddle_imag = twiddle_real * step_imag + twiddle_imag * step_real;
                twiddle_real = next_real;
            }
        }
        length <<= 1;
    }
}
