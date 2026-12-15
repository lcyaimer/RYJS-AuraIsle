import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";

const SIZE = 1024;
const SS = 2; // supersampling
const W = SIZE * SS;
const H = SIZE * SS;
const data = new Float32Array(W * H * 4);

const clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));
const smoothstep = (a, b, x) => {
  const t = clamp((x - a) / (b - a));
  return t * t * (3 - 2 * t);
};
const mix = (a, b, t) => a + (b - a) * t;

function sdRoundRect(x, y, cx, cy, hw, hh, r) {
  const qx = Math.abs(x - cx) - (hw - r);
  const qy = Math.abs(y - cy) - (hh - r);
  const ox = Math.max(qx, 0);
  const oy = Math.max(qy, 0);
  return Math.hypot(ox, oy) + Math.min(Math.max(qx, qy), 0) - r;
}

function blendPixel(ix, iy, r, g, b, a) {
  if (a <= 0) return;
  const i = (iy * W + ix) * 4;
  const dr = data[i];
  const dg = data[i + 1];
  const db = data[i + 2];
  const da = data[i + 3];
  const outA = a + da * (1 - a);
  if (outA <= 0) return;
  data[i] = (r * a + dr * da * (1 - a)) / outA;
  data[i + 1] = (g * a + dg * da * (1 - a)) / outA;
  data[i + 2] = (b * a + db * da * (1 - a)) / outA;
  data[i + 3] = outA;
}

function paint(x, y) {
  const cx = W / 2;
  const cy = H / 2;
  const u = SIZE / 1024;
  const px = x / SS;
  const py = y / SS;

  // App tile: a deep, almost black rounded square.
  const tile = sdRoundRect(x, y, cx, cy, 424 * SS * u, 424 * SS * u, 232 * SS * u);
  const tileA = 1 - smoothstep(-3 * SS, 2 * SS, tile);
  if (tileA > 0) {
    const t = clamp((px + py) / (SIZE * 2));
    const sheen = Math.exp(-Math.pow((px - SIZE * 0.28) / (SIZE * 0.34), 2) - Math.pow((py - SIZE * 0.22) / (SIZE * 0.5), 2));
    const r = mix(7, 22, t) + sheen * 10;
    const g = mix(7, 21, t) + sheen * 10;
    const b = mix(12, 34, t) + sheen * 14;
    blendPixel(Math.floor(x), Math.floor(y), r / 255, g / 255, b / 255, tileA);
  }

  // Aurora halo behind the island.
  const haloD = Math.hypot(px - SIZE / 2, py - SIZE * 0.47);
  const halo = Math.exp(-Math.pow((haloD - 210) / 115, 2)) * 0.38;
  if (halo > 0.002) {
    const ang = Math.atan2(py - SIZE * 0.47, px - SIZE / 2);
    const rr = 0.52 + 0.32 * Math.sin(ang * 2.1 + 0.7);
    const gg = 0.48 + 0.25 * Math.sin(ang * 1.7 + 2.2);
    const bb = 0.95 + 0.05 * Math.sin(ang);
    blendPixel(Math.floor(x), Math.floor(y), rr, gg, bb, clamp(halo));
  }

  // Gradient ring.
  const ringR = 286 * SS * u;
  const ringWidth = 16 * SS * u;
  const rd = Math.abs(Math.hypot(x - cx, y - cy) - ringR);
  const ringA = (1 - smoothstep(ringWidth * 0.5, ringWidth, rd)) * 0.7;
  if (ringA > 0.002) {
    const ang = (Math.atan2(y - cy, x - cx) / (Math.PI * 2) + 1) % 1;
    const stops = [
      [138, 167, 255],
      [187, 162, 255],
      [116, 240, 210],
      [255, 143, 174],
      [138, 167, 255],
    ];
    const tt = ang * (stops.length - 1);
    const i0 = Math.floor(tt);
    const f = smoothstep(0, 1, tt - i0);
    const c0 = stops[i0];
    const c1 = stops[Math.min(i0 + 1, stops.length - 1)];
    blendPixel(
      Math.floor(x),
      Math.floor(y),
      mix(c0[0], c1[0], f) / 255,
      mix(c0[1], c1[1], f) / 255,
      mix(c0[2], c1[2], f) / 255,
      ringA,
    );
  }

  // The island pill.
  const pill = sdRoundRect(x, y, cx, cy + 6 * SS * u, 270 * SS * u, 78 * SS * u, 78 * SS * u);
  const pillA = 1 - smoothstep(-2 * SS, 2 * SS, pill);
  if (pillA > 0) {
    const grad = clamp((py - (SIZE * 0.5 - 60)) / 150);
    blendPixel(Math.floor(x), Math.floor(y), mix(4, 12, grad) / 255, mix(4, 13, grad) / 255, mix(8, 22, grad) / 255, pillA);
    // Inner hairline.
    const inner = sdRoundRect(x, y, cx, cy + 6 * SS * u, 270 * SS * u - 2 * SS, 78 * SS * u - 2 * SS, 78 * SS * u);
    if (inner > 0) {
      blendPixel(Math.floor(x), Math.floor(y), 1, 1, 1, 0.07 * pillA);
    }
  }

  // Glowing status dot.
  const dotD = Math.hypot(px - (SIZE * 0.5 - 114), py - (SIZE * 0.5 + 5));
  const dotGlow = Math.exp(-Math.pow(dotD / 58, 2)) * 0.7;
  if (dotGlow > 0.002) {
    blendPixel(Math.floor(x), Math.floor(y), 0.45, 0.92, 0.82, clamp(dotGlow));
  }
  const dotA = 1 - smoothstep(21, 25, dotD);
  if (dotA > 0) {
    blendPixel(Math.floor(x), Math.floor(y), 0.55, 0.98, 0.88, dotA);
  }

  // Waveform bars.
  const bars = [34, 66, 96, 58, 84, 40];
  bars.forEach((bh, idx) => {
    const bx = SIZE * 0.5 - 58 + idx * 24;
    const barD = sdRoundRect(px, py, bx, SIZE * 0.5 + 5, 5.5, bh / 2, 5);
    const ba = 1 - smoothstep(-1.4, 1.2, barD / SS);
    if (ba > 0) {
      blendPixel(Math.floor(x), Math.floor(y), 0.82, 0.9, 1, ba * 0.92);
    }
  });
}

for (let y = 0; y < H; y++) {
  for (let x = 0; x < W; x++) {
    paint(x + 0.5, y + 0.5);
  }
}

// Downsample.
const out = Buffer.alloc(SIZE * SIZE * 4);
for (let y = 0; y < SIZE; y++) {
  for (let x = 0; x < SIZE; x++) {
    let r = 0;
    let g = 0;
    let b = 0;
    let a = 0;
    for (let sy = 0; sy < SS; sy++) {
      for (let sx = 0; sx < SS; sx++) {
        const i = ((y * SS + sy) * W + x * SS + sx) * 4;
        r += data[i];
        g += data[i + 1];
        b += data[i + 2];
        a += data[i + 3];
      }
    }
    const n = SS * SS;
    r /= n;
    g /= n;
    b /= n;
    a /= n;
    const o = (y * SIZE + x) * 4;
    out[o] = Math.round(clamp(r) * 255);
    out[o + 1] = Math.round(clamp(g) * 255);
    out[o + 2] = Math.round(clamp(b) * 255);
    out[o + 3] = Math.round(clamp(a) * 255);
  }
}

const crcTable = new Uint32Array(256);
for (let n = 0; n < 256; n++) {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  crcTable[n] = c >>> 0;
}
function crc32(buf) {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) c = crcTable[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type, body) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(body.length);
  const typeBuf = Buffer.from(type);
  const crcBuf = Buffer.alloc(4);
  crcBuf.writeUInt32BE(crc32(Buffer.concat([typeBuf, body])));
  return Buffer.concat([len, typeBuf, body, crcBuf]);
}

const ihdr = Buffer.alloc(13);
ihdr.writeUInt32BE(SIZE, 0);
ihdr.writeUInt32BE(SIZE, 4);
ihdr[8] = 8;
ihdr[9] = 6;
const raw = Buffer.alloc(SIZE * (SIZE * 4 + 1));
for (let y = 0; y < SIZE; y++) {
  raw[y * (SIZE * 4 + 1)] = 0;
  out.copy(raw, y * (SIZE * 4 + 1) + 1, y * SIZE * 4, (y + 1) * SIZE * 4);
}
const png = Buffer.concat([
  Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
  chunk("IHDR", ihdr),
  chunk("IDAT", zlib.deflateSync(raw, { level: 9 })),
  chunk("IEND", Buffer.alloc(0)),
]);

const outPath = path.resolve("src-tauri/icons/source.png");
fs.mkdirSync(path.dirname(outPath), { recursive: true });
fs.writeFileSync(outPath, png);
console.log(`Icon written: ${outPath} (${(png.length / 1024).toFixed(0)} KB)`);
