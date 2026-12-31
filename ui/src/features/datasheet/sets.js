// From the tables and drawings of single pages to the pins of the part: tables that go on over several
// pages are put together, drawings are held against the tables, and what does not fit gets a doubt.
//
// A set: { key, label, packs, count, pins, from }. A pin: { number, name, type, about, doubts: [text],
// typeDoubt, places: [{ page, box, what }], checked }. `checked` says that a second place agrees.

import { agree, packagesIn, pinType } from './names.js';

const low = (p) => (p.low && p.name && !p.name.includes('~{') ? `~{${p.name}}` : p.name);
const values = (pins) => new Set(pins.map((p) => p.number));
const shared = (a, b) => { const [x, y] = [values(a.pins), values(b.pins)]; return [...x].filter((n) => y.has(n)).length; };

/** Tables on pages that follow each other, with the same heading over the numbers. */
export function joined(tables) {
  const out = [];
  for (const t of tables) {
    const before = [...out].reverse().find((o) => o.label === t.label && t.page - o.last <= 1 && !(
      t.label ? shared(o, t) > 0.6 * Math.max(values(o.pins).size, values(t.pins).size) : shared(o, t)));
    if (before) { before.pins.push(...t.pins); before.last = t.page; } else out.push({ ...t, pins: [...t.pins], last: t.page });
  }
  return out;
}

/** One entry for every number; a pad with several names, as where chips share a pin, keeps them all. */
function gathered(pins) {
  const by = new Map();
  for (const p of pins) {
    const have = by.get(p.number);
    if (!have) by.set(p.number, { ...p, name: low(p), places: [{ page: p.page, box: p.box, what: p.what }] });
    else if (low(p) && agree(have.name, p.name) !== 1) {
      have.name = [have.name, low(p)].filter(Boolean).join('/');
      have.more = [have.more, p.more].filter(Boolean).join(', ');
      have.said = have.said || p.said;
      have.places.push({ page: p.page, box: p.box, what: p.what });
    }
  }
  return by;
}

/** Do these numbers look like the pins of a part: 1, 2, 3 … with hardly any missing, or balls in rows? */
function likely(numbers) {
  const plain = numbers.filter((n) => /^\d+$/.test(n)).map(Number);
  const balls = numbers.filter((n) => /^[A-Z]+\d+$/.test(n));
  if (balls.length > plain.length) return balls.length >= 4 && balls.includes('A1') | (balls.length > 15);
  if (plain.length < 2 || !plain.includes(1)) return false;
  return plain.length >= 0.75 * Math.max(...plain) && Math.max(...plain) >= 2;
}

const order = (a, b) => (/^\d+$/.test(a.number) && /^\d+$/.test(b.number) ? a.number - b.number : a.number.localeCompare(b.number, 'en', { numeric: true }));

/** All sets of pins of a datasheet out of what its pages gave. */
export function pinSets(tables, drawings) {
  const mark = (list, what) => list.map((s) => ({ ...s, pins: s.pins.map((p) => ({ ...p, what })) }));
  const fromTables = joined(mark(tables, 'table')).map((t) => ({ ...t, by: gathered(t.pins) })).filter((t) => likely([...t.by.keys()]));
  const drawn = mark(drawings, 'drawing').map((d) => ({ ...d, by: gathered(d.pins) }));
  const out = [];
  const used = new Set();
  const score = (a, b) => {
    let sum = 0, n = 0;
    for (const [k, p] of a.by) { const q = b.by.get(k); const s = q && agree(p.name, q.name); if (s != null) { sum += s; n++; } }
    return n ? sum / Math.max(n, 0.6 * Math.min(a.by.size, b.by.size)) : 0;
  };
  for (const t of fromTables) {
    const plain = [...t.by.keys()].filter((k) => /^\d+$/.test(k));
    const packs = packagesIn(t.label);
    const said = Math.max(0, ...packs.map((p) => p.pins));
    const same = drawn.filter((d) => Math.abs(d.by.size - Math.max(said, ...plain.map(Number))) <= 1 && score(t, d) > 0.6);
    same.forEach((d) => used.add(d));
    // A table that names no package belongs to the one below the drawing with the same pins.
    const named = packs.length ? packs : same.flatMap((d) => packagesIn(d.label)).filter((p, i, all) => all.findIndex((q) => q.name === p.name) === i);
    out.push(set(t, same, named, said));
  }
  for (const d of drawn) {
    if (used.has(d) || !likely([...d.by.keys()])) continue;
    const same = drawn.filter((e) => e !== d && !used.has(e) && e.by.size === d.by.size && score(d, e) > 0.6);
    // The most complete drawing leads.
    const text = (x) => [...x.by.values()].reduce((s, p) => s + (p.name ? 100 + p.name.length : 0), 0);
    const list = [d, ...same].sort((a, b) => text(b) - text(a));
    list.forEach((e) => used.add(e));
    const packs = list.flatMap((e) => packagesIn(e.label)).filter((p, i, all) => all.findIndex((q) => q.name === p.name) === i);
    out.push(set(list[0], list.slice(1), packs, 0));
  }
  return out.map((s, i) => ({ ...s, key: `set-${i + 1}` }));
}

function set(main, others, packs, said) {
  const count = Math.max(said, ...others.map((o) => o.by.size), ...[...main.by.keys()].filter((k) => /^\d+$/.test(k)).map(Number), 0);
  const tabbed = packs.some((p) => /^(TO|SOT)/.test(p.name));
  const pins = [];
  for (const [number, p] of main.by) {
    const doubts = [];
    let n = number;
    if (number === 'TAB' || number === 'EP') {
      // The tab of a transistor package is the same pad as the pin it is listed with.
      if (tabbed && number === 'TAB' && p.name && [...main.by.values()].some((q) => q !== p && q.name === p.name)) continue;
      n = String(count + 1);
      if (main.by.has(n)) continue;
      doubts.push(`The datasheet gives the ${number === 'TAB' ? 'tab' : 'pad in the middle'} no number; ${n} is what footprints use for it.`);
    }
    const pin = { number: n, ...(n !== number ? { pad: true } : {}), name: p.name, more: p.more, about: p.about || '', said: p.said, doubts, places: p.places, checked: false };
    for (const o of others) {
      const q = o.by.get(number);
      if (!q) continue;
      const a = agree(pin.name, q.name);
      const where = `the ${q.what} on page ${q.page}`;
      const here = `the ${p.what} on page ${p.page}`;
      if (a === null && q.name) { pin.name = q.name; pin.more = pin.more || q.more; doubts.push(`No name in ${here}; this one is from ${where}.`); pin.places.unshift(...q.places); }
      else if (a !== null && a < 0.5) {
        // A sign with a line above it loses letters more often than it gains them.
        if (q.name.startsWith('~{') && !pin.name.startsWith('~{')) { doubts.push(`The names differ: "${pin.name}" in ${here}, "${q.name}" in ${where}.`); pin.name = q.name; pin.places.unshift(...q.places); }
        else { doubts.push(`The names differ: "${pin.name}" in ${here}, "${q.name}" in ${where}.`); pin.places.push(...q.places); }
      } else if (a) {
        pin.checked = true;
        if (q.name.startsWith('~{') && a === 1 && !pin.name.includes('~{')) pin.name = q.name;
        if (pin.places.length < 4) pin.places.push(...q.places);
      }
    }
    if (!pin.name) doubts.push('No name was found for this pin.');
    finish(pin);
    pins.push(pin);
  }
  // Numbers only a drawing has.
  for (const o of others) for (const [number, q] of o.by) {
    if (pins.some((p) => p.number === number)) continue;
    const pin = { number, name: q.name, more: q.more, about: '', said: '', doubts: [`Only the ${q.what} on page ${q.page} has this pin.`], places: q.places, checked: false };
    finish(pin);
    pins.push(pin);
  }
  if (count && [...main.by.keys()].every((k) => /^\d+$|^EP$|^TAB$/.test(k))) for (let i = 1; i <= count; i++) {
    if (pins.some((p) => p.number === String(i))) continue;
    pins.push({ number: String(i), name: '', about: '', more: '', type: 'passive', typeDoubt: true, doubts: ['This number is missing in the datasheet’s list.'], places: [], checked: false });
  }
  pins.sort(order);
  return { label: main.label, packs, count: pins.length, pins, page: main.page, from: main.from, places: [main, ...others].map((s) => ({ page: s.page, box: s.box, what: s.from })) };
}

function finish(pin) {
  const { type, sure } = pinType(pin.name, pin.said, [pin.about, pin.more].join(' ').trim());
  if (/^(not connected|no connect(ion)?|n\.c\.?)$/i.test(pin.name)) pin.name = 'NC';
  if (/^(ep|epad|exposed pad|thermal pad|powerpad|die pad)$/i.test(pin.name)) pin.pad = true;
  pin.type = type;
  pin.typeDoubt = !sure;
  pin.about = pin.about || pin.more;
  delete pin.said;
}
