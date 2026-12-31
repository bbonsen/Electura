// What the words of a datasheet mean: names of packages, numbers and names of pins, kinds of pins.

import { plain } from './words.js';

// ---- packages ----------------------------------------------------------------------------------------

/** Families of packages: how the pads are arranged, and the names makers use for it. The longest name wins. */
const FAMILIES = [
  ['dual', 'SOIC', ['SOIC', 'SOICN', 'SOICW', 'SO', 'SOP', 'SO8N', 'SOW']],
  ['dual', 'TSSOP', ['TSSOP', 'HTSSOP', 'TVSOP']],
  ['dual', 'SSOP', ['SSOP', 'QSOP', 'SHRINK SMALL OUTLINE']],
  ['dual', 'MSOP', ['MSOP', 'VSSOP', 'HVSSOP', 'USOP', 'µSOP', 'UMAX', 'µMAX', 'MINI SO']],
  ['dual', 'DFN', ['DFN', 'UDFN', 'WDFN', 'TDFN', 'VDFN', 'XDFN', 'SON', 'WSON', 'VSON', 'USON', 'X2SON', 'LSON']],
  ['quad', 'QFP', ['QFP', 'LQFP', 'TQFP', 'HTQFP', 'PQFP', 'HLQFP', 'EQFP', 'VQFP']],
  ['quad', 'QFN', ['QFN', 'VQFN', 'WQFN', 'UQFN', 'TQFN', 'HVQFN', 'UFQFPN', 'VFQFPN', 'VFQFN', 'LFCSP', 'MLF', 'MLP', 'QFN-EP']],
  ['', 'LCC', ['LCCC', 'LCC', 'CLCC', 'PLCC']],
  ['dip', 'DIP', ['DIP', 'PDIP', 'CDIP', 'CERDIP', 'SPDIP', 'SDIP']],
  ['grid', 'BGA', ['BGA', 'FBGA', 'UFBGA', 'TFBGA', 'LFBGA', 'VFBGA', 'WFBGA', 'NFBGA', 'WLCSP', 'DSBGA', 'CSP', 'UCSP']],
  ['', 'LGA', ['LGA', 'VLGA', 'WLGA']],
  ['', 'SOT', ['SOT', 'TSOT', 'SC', 'TO', 'SOD', 'DO']],
];
const FAMILY = new Map(FAMILIES.flatMap(([kind, family, names]) => names.map((n) => [n, { kind, family }])));
const NAMES = [...FAMILY.keys()].sort((a, b) => b.length - a.length).map((n) => n.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('|');

const BY_NUMBER = /^(SOT|TSOT|SC|TO|SOD|DO)$/;
/** "SOIC-8", "8-pin SOIC", "D (SOIC, 8)", "TSSOP20", "SO-16", "SOT-23-5" */
const PACKAGE = new RegExp(`(?:(\\d{1,3})[\\s-]*(?:pin|lead|ball|pad|bump|ld|leads|pins)?s?[\\s,-]+(?:[a-z]+[\\s-]+)?)?(?<![A-Z0-9])(${NAMES})(?:(?:[\\s-]{0,2}|,\\s*)(\\d{1,3})(?!\\d))?(?:-(\\d{1,2})(?!\\d))?(?![a-z]{2})`, 'i');

/** The package a text names: { name, family, kind, pins, at }, or null. `pins` is 0 when the text does not say. */
export function packageIn(text) {
  const t = plain(text);
  let from = 0;
  for (;;) {
    const m = PACKAGE.exec(t.slice(from));
    if (!m) return null;
    const got = named(m, t.slice(from));
    if (got) return { ...got, at: got.at + from, end: from + m.index + m[0].length };
    from += m.index + Math.max(1, m[0].length);
  }
}

function named(m, t) {
  const word = m[2].toUpperCase();
  // "so" and "to", "do", "sc" are words, too.
  if (/^(SO|TO|DO|SC|SON|DIP|SOP)$/.test(word) && (m[2] !== word || (word.length === 2 && !m[3] && !m[1] && !new RegExp(`\\(${word}\\)`).test(t)))) return null;
  const { family, kind } = FAMILY.get(word);
  let pins = 0, name = word;
  if (BY_NUMBER.test(word)) {
    if (!m[3] || (word === 'SC' && !/^(59|70|74|75|82|88|89)$/.test(m[3])) || (word === 'DO' && +m[3] < 7)) return null;
    name = `${word}-${m[3]}`;
    pins = +(m[4] || m[1] || 0);
    if (m[4]) name += `-${m[4]}`;
    if (!pins) pins = { 'SOT-23': 3, 'SOT-323': 3, 'SOT-523': 3, 'SOT-89': 3, 'SC-70': 3, 'SC-59': 3, 'SOT-363': 6, 'SOT-353': 5, 'SOT-563': 6, 'SOT-143': 4, 'SOD-123': 2, 'SOD-323': 2, 'SOD-523': 2, 'TO-92': 3 }[name] || 0;
  } else {
    pins = +(m[3] || m[1] || 0) || (word === 'SO8N' ? 8 : 0);
    if (pins > 1000 || pins === 1) pins = 0;
    name = word === 'SO8N' ? 'SO-8' : pins ? `${word}-${pins}` : word;
  }
  return { name, word, family: family === 'SOT' ? name.replace(/^TSOT/, 'SOT').split('-').slice(0, 2).join('-') : family, kind, pins, at: m.index };
}

/** Every package a text names: "D (SOIC), P (PDIP), PW (TSSOP)" gives three. */
export function packagesIn(text) {
  const out = [];
  let rest = plain(text);
  for (let i = 0; i < 12; i++) {
    const p = packageIn(rest);
    if (!p) break;
    if (!out.some((o) => o.name === p.name)) out.push(p);
    rest = rest.slice(p.end);
  }
  return out;
}

// ---- numbers of pins ---------------------------------------------------------------------------------

const PAD = /^(e\.?p\.?|e-?pad|exposed|exposed pad|thermal|thermal pad|tab|pad|powerpad.*|die pad|center pad|centre pad|bottom pad|back ?side|epad)$/i;
const DASH = /^[-\u2013\u2014\u2212–—]+$|^n\/?a$|^x$/i;

/**
 * The pin numbers in a cell: ["1", "3", "4"], [] for a dash, or null when the text is something else.
 * `balls` also takes names such as A1; the pad in the middle comes as 'EP', a tab as 'TAB'.
 */
export function numbersIn(text, balls = false) {
  const t = plain(text).replace(/\s*\((?:\d{1,2}|note.*?)\)\s*$/i, '').trim();
  if (!t) return null;
  if (DASH.test(t)) return [];
  if (PAD.test(t)) return [/tab/i.test(t) ? 'TAB' : 'EP'];
  const out = [];
  for (const part of t.split(/\s*[,;&]\s*|\s+and\s+|\s+/).filter(Boolean)) {
    const range = /^(\d{1,3})(?:-|\.\.|to)(\d{1,3})$/.exec(part);
    if (range && +range[1] < +range[2] && +range[2] - +range[1] < 200) for (let i = +range[1]; i <= +range[2]; i++) out.push(String(i));
    else if (/^\d{1,3}$/.test(part) && part !== '0') out.push(String(+part));
    else if (balls && /^[A-HJ-NPRT-Y]{1,2}\d{1,2}$/.test(part)) out.push(part);
    else if (PAD.test(part)) out.push(/tab/i.test(part) ? 'TAB' : 'EP');
    else return null;
  }
  return out;
}

// ---- names and kinds ---------------------------------------------------------------------------------

/** The name of a pin without footnotes and without other functions in brackets: { name, more }. */
export function pinName(text) {
  let t = text.replace(/\s*\(\d{1,2}\)/g, '').replace(/[™®]|(?<=PowerPAD)TM/g, '').replace(/\s+/g, ' ').trim();
  const more = [...t.matchAll(/\(([^()]*)\)/g)].map((m) => m[1].trim()).filter(Boolean);
  const bare = t.replace(/\s*\([^()]*\)\s*/g, ' ').trim();
  if (bare) t = bare; else more.length = 0;
  // "V IN" is V with a subscript that stands a little apart.
  t = t.replace(/^([VI]) ([A-Z]{1,4}[+-]?)$/, '$1$2').replace(/\s*\/\s*/g, '/').replace(/^[,;:]+|[,;:]+$/g, '').trim();
  return { name: t.slice(0, 60), more: more.join(', ').slice(0, 200) };
}

const SUPPLY = /^(a|d|p|av|dv|pv|io|usb_|adc_|vreg_)?(vcc|vdd|vin|vbat|vbus|vio|v\+|pwr|vsup|vsupply|vref\+)([a-z0-9_]*)?$|^v[sm]\d*$|^[+]?\d+v\d*$|^(iovdd|dvdd|avcc|avdd|pvdd|pvin|avin|vpp)\d*$/i;
const GROUND = /^(a|d|p|s|c|q|e)?(gnd|vss|vee|ground)[a-z]?\d*(\/.*)?$|^(ep|epad|pad|thermal ?pad|exposed ?pad|powerpad|v-|com|0v)$/i;

/**
 * The electrical kind of a pin: { type, sure, how }. `said` is the text of a column for it, `about` the
 * description. `sure` is false when it follows from the name alone or from nothing.
 */
export function pinType(name, said = '', about = '') {
  const s = plain(said).trim().toLowerCase();
  const n = name.replace(/~\{([^}]*)\}/g, '$1').trim();
  const first = n.split(/[/\s]/)[0];
  if (/^(nc|n\.c\.?|dnc|n\/c|no connect(ion)?|not connected)$/i.test(n) || /^(nc|n\/c|no connect)/.test(s)) return { type: 'nc', sure: true, how: 'name' };
  if (GROUND.test(first) || GROUND.test(n)) return { type: 'power_in', sure: true, how: 'name' };
  const open = /open[- ](drain|collector)/i.test(`${s} ${about}`);
  const of = {
    output: open ? 'open_collector' : /\b(regulat\w+|supply|converter)\b.*\boutput\b|output voltage|\b(regulated|supply) output\b/i.test(about) && !/sense|feedback/i.test(about) ? 'power_out' : 'output',
  };
  if (s && !DASH.test(s)) {
    const bare = s.replace(/[^a-z/ ]/g, ' ').replace(/\s+/g, ' ').trim();
    if (/^(io|i\/o|b|bi|bidir.*|bi-?directional.*|input ?\/ ?output.*|in ?\/ ?out.*|i ?\/ ?o ?\/ ?.*|di\/?o.*|digital io.*|digital i\/o.*|usb io.*|dio|i\/o.*)$/.test(bare)) return { type: 'bidirectional', sure: true, how: 'table' };
    if (/^(p|pwr|s|supply|power|ps|supply pin|power supply|power input|supply input)\b/.test(bare)) return { type: /output/.test(bare) ? 'power_out' : 'power_in', sure: true, how: 'table' };
    if (/^(g|gnd|ground)\b/.test(bare)) return { type: 'power_in', sure: true, how: 'table' };
    if (/^(i|in|input|di|ai|digital in(put)?|analog(ue)? in(put)?|input only)\b/.test(bare)) return SUPPLY.test(first) ? { type: 'power_in', sure: true, how: 'table' } : { type: 'input', sure: true, how: 'table' };
    if (/^(o|out|output|do|ao|digital out(put)?|analog(ue)? out(put)?|od|open drain output)\b/.test(bare)) return { type: /^od\b/.test(bare) ? 'open_collector' : of.output, sure: true, how: 'table' };
  }
  if (SUPPLY.test(first)) return { type: 'power_in', sure: true, how: 'name' };
  const a = about.toLowerCase();
  if (/^(serial |parallel |digital |analog(ue)? |shift |clock |data |chip |output enable |master |\w+ ){0,5}in(put)?\b/.test(a) && !/^\S*\s*in(put)?\/out/.test(a)) return { type: 'input', sure: true, how: 'description' };
  if (/^(serial |parallel |digital |analog(ue)? |data |\w+ ){0,3}out(put)?\b/.test(a)) return { type: of.output, sure: true, how: 'description' };
  if (/\bsupply\b/.test(a) && !/\bcurrent\b/.test(a)) return { type: 'power_in', sure: false, how: 'description' };
  if (/^(p[a-k]\d{1,2}|gpio_?\d+|io\d+|p\d\.\d+|sda)\b/i.test(first)) return { type: 'bidirectional', sure: false, how: 'name' };
  return { type: 'passive', sure: false, how: '' };
}

const NONE = /^(NC|NOTCONNECTED|NOCONNECT(ION)?|N\/C|DNC)$/;
/** The parts of a name as they compare: case, brackets, overlines and spaces do not count. */
function parts(name) {
  const all = plain(name).toUpperCase().replace(/~\{([^}]*)\}/g, '$1').split(/[/,|]|\s+or\s+/i).map((t) => t.replace(/\[.*?\]|[\s_~()\u0304-]/g, '')).filter(Boolean);
  return all.map((t) => (NONE.test(t) ? 'NC' : t));
}

/**
 * How well two names of a pin agree: 1 the same, 0.5 one has more functions than the other, 0.3 one only
 * begins like the other, 0 different, null when one is missing.
 */
export function agree(a, b) {
  const [p, q] = [parts(a), parts(b)];
  if (!p.length || !q.length) return null;
  if (p.join() === q.join() || (p.length === q.length && p.every((x) => q.includes(x)))) return 1;
  if (p.every((x) => q.includes(x)) || q.every((x) => p.includes(x))) return 0.5;
  const [s, l] = [p.join(''), q.join('')].sort((x, y) => x.length - y.length);
  return s.length > 2 && l.startsWith(s) && !/^\d/.test(l.slice(s.length)) ? 0.3 : 0;
}
