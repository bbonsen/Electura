// Numbers, levels and colours of the map.

const tidy = (v) => Number(v.toPrecision(6));

/** A number with three digits that count, and a unit with the prefix that suits it. */
export function withUnit(value, unit) {
  const size = Math.abs(value);
  const [scale, prefix] = size >= 0.9995 || size === 0 ? [1, ''] : size >= 0.9995e-3 ? [1e3, 'm'] : size >= 0.9995e-6 ? [1e6, 'µ'] : [1e9, 'n'];
  return `${digits(value * scale)} ${prefix}${unit}`;
}
export function digits(v) {
  const size = Math.abs(v);
  return String(Number(v.toFixed(size >= 99.95 ? 0 : size >= 9.995 ? 1 : 2)));
}

/** One unit for all levels, that of the highest: { unit, number(level) }. */
export function commonUnit(levels, unit) {
  const [, prefixed] = withUnit(levels.at(-1) ?? 1, unit).split(' ');
  const scale = { m: 1e3, µ: 1e6, n: 1e9 }[prefixed.length > unit.length ? prefixed[0] : ''] || 1;
  return { unit: prefixed, number: (v) => String(tidy(v * scale)) };
}

/** `0.5`, `500m`, `500 mA`, `3,3 V`: what a person types for a value, or null. */
export function readNumber(text, unit) {
  const m = new RegExp(`^\\s*([-+]?(?:\\d+[.,]?\\d*|[.,]\\d+))\\s*([kmuµμ]?)\\s*(?:${unit})?\\s*$`, 'i').exec(text);
  if (!m) return null;
  const scale = { k: 1e3, m: 1e-3, u: 1e-6, µ: 1e-6, μ: 1e-6 }[m[2].toLowerCase()] ?? 1;
  return Number((Number(m[1].replace(',', '.')) * scale).toPrecision(12));
}

/** Round numbers at equal distances between two values: four to ten of them. */
export function evenLevels(least, most) {
  const range = most - least;
  if (!(range > 0)) return [];
  const ten = 10 ** Math.floor(Math.log10(range / 5));
  const step = ten * [1, 2, 5, 10].find((f) => range / (ten * f) <= 10);
  const out = [];
  for (let i = Math.floor(least / step) + 1; i * step < most - step * 1e-6; i++) out.push(tidy(i * step));
  return out;
}

/** 1, 2, 5, 10, …: for what differs a hundredfold from place to place. Up to seven, the highest last. */
export function growingLevels(most) {
  if (!(most > 0)) return [];
  const out = [];
  for (let e = Math.floor(Math.log10(most)); out.length < 7; e--) {
    for (const f of [5, 2, 1]) if (f * 10 ** e < most && out.length < 7) out.unshift(tidy(f * 10 ** e));
  }
  return out;
}

/** From little to much: always further away from the background, so that it reads without its hue. */
const RAMPS = {
  dark: ['#3f3478', '#7a3f97', '#b74c86', '#e8705f', '#f9a94f', '#fbe07c', '#fffbe0'],
  light: ['#fbe08a', '#f7b45c', '#e67d58', '#c24f72', '#8c3a80', '#532d74', '#23184a'],
};
const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));

/** `count` colours as [r, g, b]. */
export function ramp(count, theme) {
  const stops = RAMPS[theme === 'light' ? 'light' : 'dark'].map(rgb);
  return Array.from({ length: count }, (_, i) => {
    const at = count > 1 ? (i / (count - 1)) * (stops.length - 1) : (stops.length - 1) / 2;
    const k = Math.min(Math.floor(at), stops.length - 2);
    return stops[k].map((v, c) => Math.round(v + (stops[k + 1][c] - v) * (at - k)));
  });
}

/** How bright a colour is, 0 to 1 (relative luminance of WCAG 2). */
export function brightness([r, g, b]) {
  const [x, y, z] = [r, g, b].map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
  return 0.2126 * x + 0.7152 * y + 0.0722 * z;
}
