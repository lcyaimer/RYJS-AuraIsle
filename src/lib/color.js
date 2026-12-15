function clampChannel(value) {
  return Math.max(0, Math.min(255, Math.round(value)));
}

export function normalizeHexColor(value, fallback = "#000000") {
  const raw = String(value || "").trim();
  const short = raw.match(/^#([0-9a-f])([0-9a-f])([0-9a-f])$/i);
  if (short) {
    return `#${short[1]}${short[1]}${short[2]}${short[2]}${short[3]}${short[3]}`.toLowerCase();
  }
  return /^#[0-9a-f]{6}$/i.test(raw) ? raw.toLowerCase() : fallback;
}

export function hexToRgb(value) {
  const hex = normalizeHexColor(value).slice(1);
  return {
    r: Number.parseInt(hex.slice(0, 2), 16),
    g: Number.parseInt(hex.slice(2, 4), 16),
    b: Number.parseInt(hex.slice(4, 6), 16),
  };
}

export function rgbToHex({ r, g, b }) {
  return `#${[r, g, b]
    .map((channel) => clampChannel(channel).toString(16).padStart(2, "0"))
    .join("")}`;
}

export function mixColor(value, target, amount) {
  const source = hexToRgb(value);
  const mix = Math.max(0, Math.min(1, Number(amount) || 0));
  return rgbToHex({
    r: source.r + (target.r - source.r) * mix,
    g: source.g + (target.g - source.g) * mix,
    b: source.b + (target.b - source.b) * mix,
  });
}

export function relativeLuminance(value) {
  const { r, g, b } = hexToRgb(value);
  const channel = (part) => {
    const normalized = part / 255;
    return normalized <= 0.03928
      ? normalized / 12.92
      : ((normalized + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

/**
 * Build the island's CSS custom properties from the selected base color.
 * Dark bases keep the original night-glass look; light bases flip the ink so
 * lyrics and clock stay readable, and every blend is done here instead of
 * relying on newer color-mix support in the WebView.
 */
export function islandPalette(value) {
  const color = normalizeHexColor(value);
  const lum = relativeLuminance(color);
  const light = lum > 0.42;
  const ink = light ? { r: 13, g: 14, b: 20 } : { r: 246, g: 247, b: 252 };
  const inkRgb = `${ink.r}, ${ink.g}, ${ink.b}`;
  const inkHex = rgbToHex(ink);

  const isBlack = color === "#000000";
  const top = isBlack ? "#14141d" : mixColor(color, { r: 255, g: 255, b: 255 }, light ? 0.36 : 0.09);
  const mid = isBlack ? "#08080d" : mixColor(color, { r: 0, g: 0, b: 0 }, light ? 0.06 : 0.28);
  const bottom = isBlack ? "#0c0b12" : mixColor(color, { r: 0, g: 0, b: 0 }, light ? 0.14 : 0.45);
  const hoverTop = isBlack ? "#13131c" : mixColor(color, { r: 255, g: 255, b: 255 }, light ? 0.45 : 0.14);
  const hoverBottom = isBlack ? "#0a0a11" : mixColor(color, { r: 0, g: 0, b: 0 }, light ? 0.08 : 0.5);
  const nearBlack = lum < 0.012;
  const accent = light
    ? mixColor(color, { r: 0, g: 0, b: 0 }, 0.66)
    : nearBlack
      ? "#8fa9ff"
      : mixColor(color, { r: 255, g: 255, b: 255 }, 0.48);
  const accentRgb = hexToRgb(accent);

  return {
    "--island-base": color,
    "--island-ink": inkHex,
    "--island-ink-rgb": inkRgb,
    "--island-contrast": light ? "#f8f9ff" : "#0b0c13",
    "--island-bg": `radial-gradient(120% 180% at 50% -55%, rgba(255, 255, 255, ${light ? 0.26 : 0.07}), transparent 58%), linear-gradient(152deg, ${top} 0%, ${mid} 58%, ${bottom} 100%)`,
    "--island-bg-hover": `radial-gradient(110% 150% at 12% -20%, rgba(255, 255, 255, ${light ? 0.24 : 0.08}), transparent 56%), linear-gradient(152deg, ${hoverTop} 0%, ${mid} 58%, ${hoverBottom} 100%)`,
    "--island-border": light
      ? "rgba(20, 20, 28, 0.16)"
      : "rgba(255, 255, 255, 0.09)",
    "--island-line": `rgba(${inkRgb}, 0.1)`,
    "--island-accent": accent,
    "--island-glow": `rgba(${accentRgb.r}, ${accentRgb.g}, ${accentRgb.b}, ${light ? 0.2 : 0.3})`,
    "--island-shadow": light
      ? "0 14px 42px -24px rgba(0, 0, 0, 0.32)"
      : "0 14px 42px -24px rgba(0, 0, 0, 0.75)",
  };
}
