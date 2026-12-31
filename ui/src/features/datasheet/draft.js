// The part as the user reviews it: every value with the place it came from, and with a doubt where
// there is one. Nothing here is saved; draft.js only knows what is still open and what the wizard and
// the symbol editor get in the end.
//
//   draft.part    { name, prefix, description }      each a value
//   draft.pins    [{ key, number, name, type, about }]   number, name and type are values
//   draft.land    { kind, fields: { pitch, … } }, or { standard: id } for a footprint that is there
//   draft.height  a value
//
// A value is { value, doubt, place, by }: `by` is 'text', 'model', 'both' or 'user'. A doubt goes away
// when the user changes the value or says it is right.

import { agree } from './names.js';

/** Fields of the footprint wizard for each arrangement; those behind the bar may stay empty. */
export const FIELDS = {
  dual: ['pins', 'pitch', 'distance', 'padLength', 'padWidth', 'bodyW', 'bodyL', '|', 'epW', 'epL'],
  quad: ['pins', 'pitch', 'distance', 'distanceY', 'padLength', 'padWidth', 'bodyW', 'bodyL', 'sidePins', '|', 'epW', 'epL'],
  dip: ['pins', 'pitch', 'distance', 'padWidth', 'drill', 'bodyW', 'bodyL'],
  grid: ['columns', 'rows', 'emptyMiddle', 'pitch', 'padWidth', 'bodyW', 'bodyL'],
  chip: ['distance', 'padLength', 'padWidth', 'bodyW', 'bodyL'],
};
export const OPTIONAL = new Set(['epW', 'epL', 'distanceY', 'sidePins', 'emptyMiddle']);
const LIMIT = { pins: 1000, columns: 60, rows: 60, sidePins: 250, emptyMiddle: 60 };

const val = (value, more = {}) => ({ value, doubt: '', place: null, by: 'text', ...more });

/** Is this value still waiting for the user? */
export const open = (v) => !!v?.doubt;
/** The user changed it, or looked at it and says it is right. */
export function settle(v, value = v.value) { v.changed ||= value !== v.value; v.value = value; v.doubt = ''; v.by = 'user'; }

/** A new draft from what was read without a model. `set` and `pack` may be null. */
export function makeDraft({ part = {}, set = null, pack = null, clockwise = null }) {
  const draft = {
    part: {
      name: val(part.name?.value || '', { place: part.name?.place || null }),
      prefix: val('U', { by: 'user' }),
      description: val(part.description?.value || '', { place: part.description?.place || null }),
    },
    pins: (set?.pins || []).map(pinOf),
    land: landOf(pack, set),
    // Pads of a wizard or a standard footprint would be mirrored for such a part.
    order: clockwise && val('clockwise', { place: clockwise, doubt: 'The datasheet says that the pins are counted clockwise, but most footprints count them counterclockwise. Compare the numbers with the drawing. In the footprint editor, select all pads and press X to mirror them.' }),
    height: pack?.fields.height ? val(pack.fields.height.value, { doubt: pack.fields.height.doubt || '', place: pack.fields.height.place }) : val(null),
  };
  padInMiddle(draft);
  return draft;
}

let keys = 0;
function pinOf(p) {
  const place = p.places[0] || null;
  return {
    key: `pin-${++keys}`, about: p.about || '', pad: !!p.pad, others: p.places.slice(1),
    number: val(p.number, { place }),
    name: val(p.name, { place, doubt: p.doubts.join(' ') }),
    type: val(p.type, { place, doubt: p.typeDoubt ? 'The datasheet does not say it in so many words; this is a guess.' : '' }),
  };
}
export const newPin = (number = '') => ({ key: `pin-${++keys}`, about: '', pad: false, others: [], number: val(number, { by: 'user' }), name: val('', { by: 'user' }), type: val('passive', { by: 'user' }) });

function landOf(pack, set) {
  const kind = pack?.kind || set?.packs.find((p) => p.kind)?.kind || '';
  const land = { kind: FIELDS[kind] ? kind : '', fields: {}, standard: '' };
  if (!land.kind) return land;
  const count = pack?.pins || set?.packs.find((p) => p.pins)?.pins || set?.pins.filter((p) => !p.pad).length || 0;
  for (const f of FIELDS[land.kind]) {
    if (f === '|') continue;
    const have = pack?.fields[f];
    if (f === 'pins') land.fields.pins = val(count || null, { doubt: count ? '' : 'Not found.' });
    else if (have) land.fields[f] = val(have.value || null, { doubt: have.doubt || '', place: have.place });
    else land.fields[f] = val(null, { doubt: OPTIONAL.has(f) ? '' : 'Not found in the text of the datasheet.' });
  }
  return land;
}

/** A pad in the middle that only the pins or only the pads know about. */
export function padInMiddle(draft) {
  const { fields, standard, kind } = draft.land;
  if (standard || !fields.epW || !(kind === 'dual' || kind === 'quad')) return;
  const pin = draft.pins.find((p) => p.pad);
  if (pin && !fields.epW.value && !fields.epW.doubt && fields.epW.by !== 'user') fields.epW.doubt = `Pin ${pin.number.value} is a pad in the middle, but no size was found for it. If this package has none, take the pin out.`;
  if (!pin && fields.epW.value && !fields.epW.doubt && fields.epW.by !== 'user' && fields.pins?.value === draft.pins.length) fields.epW.doubt = 'The package has a pad in the middle, but no pin was found for it.';
}

export const hasOrder = ({ order, land }) => !!order && !!(land.standard || ['dual', 'quad', 'dip'].includes(land.kind));

/** Every value of the draft that ends up in the part, with a name for it. */
export function values(draft) {
  const out = [['Name', draft.part.name], ['Description', draft.part.description]];
  for (const p of draft.pins) for (const [k, label] of [['number', 'number'], ['name', 'name'], ['type', 'kind']]) out.push([`Pin ${p.number.value} ${label}`, p[k]]);
  if (!draft.land.standard) for (const [k, v] of Object.entries(draft.land.fields)) out.push([k, v]);
  if (hasOrder(draft)) out.push(['order of the pads', draft.order]);
  if (draft.height.value != null) out.push(['height', draft.height]);
  return out;
}
export const doubts = (draft) => values(draft).filter(([, v]) => open(v));

/** What keeps the draft from going on to the editors, as text; doubts are not among it. */
export function problems(draft) {
  const out = [];
  if (!draft.part.name.value.trim()) out.push('The part has no name.');
  if (!draft.pins.length) out.push('There are no pins.');
  const seen = new Set(), twice = new Set();
  for (const p of draft.pins) { const n = p.number.value.trim(); if (!n) out.push(`The pin "${p.name.value}" has no number.`); else if (seen.has(n)) twice.add(n); seen.add(n); }
  if (twice.size) out.push(`These numbers are there twice: ${[...twice].join(', ')}.`);
  const { land } = draft;
  if (!land.standard && land.kind) {
    const missing = Object.entries(land.fields).filter(([k, v]) => !OPTIONAL.has(k) && !(v.value > 0));
    if (missing.length) out.push(`The footprint needs ${missing.length === 1 ? 'one more value' : `${missing.length} more values`}.`);
  }
  return out;
}

/** What footprint.wizard takes, or null while something is missing. */
export function wizardSpec(draft) {
  const { land } = draft;
  if (land.standard || !land.kind) return null;
  const spec = { kind: land.kind };
  for (const [k, v] of Object.entries(land.fields)) {
    if (!OPTIONAL.has(k) && !(v.value > 0)) return null;
    spec[k] = v.value || 0;
  }
  if (!(spec.epW > 0 && spec.epL > 0)) { if ('epW' in spec) spec.epW = spec.epL = 0; }
  return spec;
}

/** Where the pins go on a box symbol: supplies on top, grounds at the bottom, outputs on the right. */
export function sides(pins) {
  const list = pins.map((p) => ({ number: p.number.value.trim(), name: p.name.value.trim(), type: p.type.value }));
  const ground = (p) => p.type === 'power_in' && /gnd|vss|vee|ground|^ep$|pad|^v-$/i.test(p.name);
  const free = [];
  for (const p of list) {
    if (ground(p)) p.side = 'bottom';
    else if (p.type === 'power_in') p.side = 'top';
    else if (p.type === 'output' || p.type === 'power_out' || p.type === 'open_collector' || p.type === 'open_emitter' || p.type === 'tri_state') p.side = 'right';
    else if (p.type === 'input') p.side = 'left';
    else free.push(p);
  }
  // Ports and pins without a direction fill both sides evenly and stay in order.
  let [left, right] = ['left', 'right'].map((s) => list.filter((p) => p.side === s).length);
  const half = Math.max(0, Math.min(free.length, Math.ceil((free.length + right - left) / 2)));
  free.forEach((p, i) => { p.side = i < half ? 'left' : 'right'; });
  return list;
}

// ---- answers of a model --------------------------------------------------------------------------------------

const differs = (a, b) => `Read from the text: ${a}. The model says: ${b}.`;

/**
 * Take up what the model said, `answer` as checked by answer.js. What was read from the text stays where
 * both say the same or only the text was sure; where they differ the value gets a doubt.
 */
export function merge(draft, answer) {
  // A value that was held against a model before keeps its doubt: a model that agrees with itself
  // proves nothing. Only the text of the datasheet or the user can clear one.
  const again = (v, now) => { v.doubt ||= v.by === 'model' ? `An earlier answer: ${v.value}. The model now says: ${now}.` : differs(v.value, now); };
  const none = !draft.pins.length;
  if (answer.pins.length) {
    const said = new Map(answer.pins.map((p) => [p.number, p]));
    for (const p of draft.pins) {
      const m = said.get(p.number.value);
      if (!m) { if (p.name.by !== 'user') p.name.doubt = [p.name.doubt, 'The model does not have this pin.'].filter(Boolean).join(' '); continue; }
      said.delete(p.number.value);
      if (p.name.by !== 'user') {
        const a = agree(p.name.value, m.name);
        if (p.name.asked && p.name.value) { if (a !== null && a < 0.5) again(p.name, m.name); }
        else if (a >= 0.5) { p.name.by = 'both'; if (a === 1) p.name.doubt = ''; }
        else if (!p.name.value || p.name.doubt) p.name = val(m.name, { by: 'model', place: m.place || p.name.place, doubt: p.name.value ? differs(p.name.value, m.name) : m.doubt });
        else p.name.doubt = differs(p.name.value, m.name);
        p.name.asked = true;
      }
      if (p.type.by !== 'user' && m.type) {
        if (p.type.asked) { if (m.type !== p.type.value) again(p.type, m.type); }
        else if (m.type === p.type.value) { p.type.by = 'both'; p.type.doubt = ''; }
        else if (p.type.doubt) p.type = val(m.type, { by: 'model', place: m.place || p.type.place, doubt: 'The model says so; the text of the datasheet has no column for it.' });
        else p.type.doubt = differs(p.type.value, m.type);
        p.type.asked = true;
      }
      if (!p.about) p.about = m.about;
    }
    for (const m of said.values()) {
      const extra = none ? m.doubt : ['Only the model has this pin.', m.doubt].filter(Boolean).join(' ');
      draft.pins.push({ key: `pin-${++keys}`, about: m.about, pad: m.pad, others: [], number: val(m.number, { by: 'model', place: m.place }), name: val(m.name, { by: 'model', place: m.place, doubt: extra }), type: val(m.type || 'passive', { by: 'model', place: m.place, doubt: m.type ? '' : 'The model does not say what kind of pin this is.' }) });
      const { name, type } = draft.pins.at(-1);
      name.asked = type.asked = true;
    }
    draft.pins.sort((a, b) => a.number.value.localeCompare(b.number.value, 'en', { numeric: true }));
  }
  if (answer.kind && !draft.land.kind && !draft.land.standard) draft.land = landOf({ kind: answer.kind, pins: draft.pins.filter((p) => !p.pad).length, fields: {} }, null);
  const { land } = draft;
  const take = (have, m) => {
    if (!have || have.by === 'user') return have;
    const same = have.value != null && Math.abs(have.value - m.value) <= Math.max(0.021, 0.004 * m.value);
    if (have.asked && have.value) { if (!same) again(have, m.value); return have; }
    return { ...compared(have, m, same), asked: true };
  };
  const compared = (have, m, same) => {
    if (same) return { ...have, by: 'both', doubt: m.doubt && have.doubt ? have.doubt : '' };
    if (have.value == null || !have.value) return val(m.value, { by: 'model', place: m.place, doubt: m.doubt });
    if (have.doubt) return val(m.value, { by: 'model', place: m.place, doubt: `${m.doubt ? `${m.doubt} ` : ''}Without the model it was ${have.value}.` });
    return { ...have, doubt: differs(have.value, m.value) };
  };
  if (!land.standard) for (const [k, m] of Object.entries(answer.fields)) {
    if (land.fields[k] && m.value > 0 && m.value <= (LIMIT[k] || 200)) land.fields[k] = take(land.fields[k], m);
  }
  if (answer.fields.height) draft.height = take(draft.height, answer.fields.height);
  for (const k of ['name', 'description']) if (answer.part[k] && !draft.part[k].value) draft.part[k] = val(answer.part[k].value, { by: 'model', place: answer.part[k].place, doubt: answer.part[k].doubt });
  padInMiddle(draft);
  return draft;
}
