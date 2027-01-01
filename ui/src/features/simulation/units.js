// Values as people write and read them: 4.7k, 100 nF, 2.2 MHz.

const PREFIXES = [['T', 1e12], ['G', 1e9], ['M', 1e6], ['k', 1e3], ['', 1], ['m', 1e-3], ['µ', 1e-6], ['n', 1e-9], ['p', 1e-12], ['f', 1e-15]];
const SCALE = { ...Object.fromEntries(PREFIXES), u: 1e-6, μ: 1e-6, K: 1e3 };
/** Units that are written without a prefix. */
const BARE = new Set(['', '%', '°', 'dB', '°C', 'V/µs', 'switch', 'side']);

/** Prefix and scale that suit a value of this size. */
export function scaleFor(size, unit = '') {
  if (BARE.has(unit) || !(size > 0)) return ['', 1];
  return PREFIXES.find(([, s]) => size >= s * 0.99995) || PREFIXES.at(-1);
}

const tidy = (v, digits) => {
  const n = Number(v.toPrecision(digits));
  return Math.abs(n) >= 1e6 || (n && Math.abs(n) < 1e-3) ? n.toExponential().replace('e+', 'e') : String(n);
};

/** 0.0047, 'F' -> '4.7 mF'. */
export function show(value, unit = '', digits = 4) {
  if (value == null || !Number.isFinite(value)) return '–';
  const [prefix, scale] = scaleFor(Math.abs(value), unit);
  const space = unit === '°' ? '' : ' ';
  return `${tidy(value / scale, digits)}${prefix || unit ? space : ''}${prefix}${unit}`.replace('-', '−');
}
/** The same for a field: with a minus that can be typed, and as exact as it is. */
export const written = (value, unit = '') => (value == null ? '' : show(value, unit, 9).replace('−', '-'));

/** What a person types for a value, or null. `m` is a thousandth and `M` a million, whatever the unit. */
export function read(text, unit = '') {
  let t = String(text).trim().replace(/[−–]/g, '-').replace('Ω', 'Ω');
  const names = { Ω: ['Ω', 'ohm', 'R'], '°C': ['°C', 'C'], '°': ['°', 'deg'] }[unit] || [unit];
  for (const n of names) if (n && t.length > n.length && t.toLowerCase().endsWith(n.toLowerCase())) { t = t.slice(0, -n.length).trim(); break; }
  const m = /^([-+]?(?:\d+[.,]?\d*|[.,]\d+)(?:e[-+]?\d+)?)\s*([TGMKkmuµμnpf]?)$/i.exec(t);
  if (!m) return null;
  const scale = m[2] ? SCALE[m[2]] : 1;
  if (scale === undefined || (m[2] && BARE.has(unit) && unit !== '')) return null;
  return Number((Number(m[1].replace(',', '.')) * scale).toPrecision(12));
}

/** The voltage a net is named after: +5V is 5, +3V3 is 3.3, -12V is -12; else null. */
export function namedVoltage(net) {
  const m = /(?:^|\/)([-+]?)(\d+)(?:[.,](\d+)V?|V(\d*))A?$/i.exec(net || '');
  return m ? Number(`${m[1] === '-' ? '-' : ''}${m[2]}.${m[3] || m[4] || 0}`) : null;
}
