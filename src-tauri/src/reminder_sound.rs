//! Small, self-contained reminder chimes.
//!
//! The sounds are synthesised at runtime as 16-bit PCM WAV data and handed to
//! Windows' `PlaySound` memory player. Keeping them generated avoids shipping
//! extra assets, and playback does not depend on the WebView's autoplay policy.

const SAMPLE_RATE: u32 = 44_100;

struct Note {
    start: f32,
    duration: f32,
    frequency: f32,
    gain: f32,
}

fn pattern(level: &str, kind: &str) -> Vec<Note> {
    if kind == "countdown" {
        // A short, economical two-note timer bell.
        return vec![
            Note {
                start: 0.0,
                duration: 0.42,
                frequency: 784.0,
                gain: 0.26,
            },
            Note {
                start: 0.26,
                duration: 0.62,
                frequency: 1_174.7,
                gain: 0.22,
            },
        ];
    }
    match level {
        "critical" => vec![
            Note {
                start: 0.0,
                duration: 0.26,
                frequency: 880.0,
                gain: 0.24,
            },
            Note {
                start: 0.16,
                duration: 0.30,
                frequency: 1_174.7,
                gain: 0.23,
            },
            Note {
                start: 0.38,
                duration: 0.24,
                frequency: 880.0,
                gain: 0.25,
            },
            Note {
                start: 0.54,
                duration: 0.30,
                frequency: 1_174.7,
                gain: 0.24,
            },
            Note {
                start: 0.78,
                duration: 0.72,
                frequency: 1_568.0,
                gain: 0.21,
            },
            Note {
                start: 1.10,
                duration: 0.58,
                frequency: 1_174.7,
                gain: 0.16,
            },
        ],
        "important" => vec![
            Note {
                start: 0.0,
                duration: 0.36,
                frequency: 523.3,
                gain: 0.22,
            },
            Note {
                start: 0.18,
                duration: 0.42,
                frequency: 659.3,
                gain: 0.23,
            },
            Note {
                start: 0.40,
                duration: 0.46,
                frequency: 784.0,
                gain: 0.24,
            },
            Note {
                start: 0.70,
                duration: 0.78,
                frequency: 1_046.5,
                gain: 0.20,
            },
        ],
        _ => vec![
            Note {
                start: 0.0,
                duration: 0.32,
                frequency: 659.3,
                gain: 0.19,
            },
            Note {
                start: 0.16,
                duration: 0.38,
                frequency: 880.0,
                gain: 0.20,
            },
            Note {
                start: 0.38,
                duration: 0.62,
                frequency: 1_318.5,
                gain: 0.17,
            },
        ],
    }
}

fn total_duration(notes: &[Note]) -> f32 {
    notes
        .iter()
        .map(|note| note.start + note.duration)
        .fold(0.0_f32, f32::max)
        + 0.08
}

fn render(level: &str, kind: &str) -> Vec<u8> {
    let notes = pattern(level, kind);
    let duration = total_duration(&notes);
    let sample_count = (duration * SAMPLE_RATE as f32).ceil() as usize;
    let mut samples = vec![0.0_f32; sample_count];

    for note in &notes {
        let start = (note.start * SAMPLE_RATE as f32) as usize;
        let length = (note.duration * SAMPLE_RATE as f32) as usize;
        let attack = (0.012 * SAMPLE_RATE as f32) as usize;
        for index in 0..length {
            let position = start + index;
            if position >= samples.len() {
                break;
            }
            let time = index as f32 / SAMPLE_RATE as f32;
            let envelope = if index < attack && attack > 0 {
                index as f32 / attack as f32
            } else {
                (-3.4 * time / note.duration.max(0.05)).exp()
            };
            let release = if index + 1 >= length {
                0.0
            } else {
                ((length - index) as f32 / (0.02 * SAMPLE_RATE as f32).max(1.0)).min(1.0)
            };
            let fundamental = (std::f32::consts::TAU * note.frequency * time).sin();
            let harmonic = (std::f32::consts::TAU * note.frequency * 2.0 * time).sin() * 0.18;
            samples[position] += (fundamental + harmonic) * envelope * release * note.gain;
        }
    }

    let data_bytes = sample_count * 2;
    let mut wav = Vec::with_capacity(44 + data_bytes);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data_bytes as u32).to_le_bytes());
    for sample in samples {
        let clamped = sample.clamp(-1.0, 1.0);
        let value = (clamped * 32_767.0) as i16;
        wav.extend_from_slice(&value.to_le_bytes());
    }
    wav
}

#[cfg(windows)]
pub fn play(level: &str, kind: &str) {
    let wav = render(level, kind);
    std::thread::spawn(move || unsafe {
        use windows::core::PCWSTR;
        use windows::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC};
        let _ = PlaySoundW(
            PCWSTR(wav.as_ptr() as *const u16),
            None,
            SND_MEMORY | SND_NODEFAULT | SND_SYNC,
        );
    });
}

#[cfg(not(windows))]
pub fn play(_level: &str, _kind: &str) {}
