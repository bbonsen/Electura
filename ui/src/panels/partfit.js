// A found part that comes without symbol and footprint: what of the library fits, with the reason. The
// user chooses both. Nothing is chosen for them, as a wrong symbol or footprint shows only on the board.

import { h, fail } from '../ui.js';
import { call } from '../core.js';
import * as lib from '../library.js';
import * as kicad from '../kicad/index.js';
import { catalog, footprintByName } from '../board/board.js';

/** Choices by found part, kept while the picker is open. */
const choices = new WeakMap();
export const NONE = '-';

const choiceOf = (part) => {
  if (!choices.has(part)) choices.set(part, { symbol: '', footprint: '', words: { symbol: '', footprint: '' }, fit: null });
  return choices.get(part);
};

/** What the core suggests. Pins go along only for the chosen symbol: a library can be large. */
function suggest(part, c) {
  // The core knows its own symbols; of KiCad's only the chosen one matters.
  const theirs = kicad.symbolNow(c.symbol);
  const symbols = [...lib.ownSymbols(), ...(theirs ? [theirs] : [])].map((s) => ({ id: s.id, name: s.name, props: s.props || {}, power: !!s.power, pins: s.id === c.symbol ? s.pins || [] : [] }));
  try {
    c.fit = call('parts.fit', { part, symbols, ...(c.symbol ? { symbol: c.symbol } : {}) });
  } catch (err) {
    fail(err);
    c.fit = { symbols: [], footprints: [] };
  }
}

/** The symbol and what the part gets with it, or null while something is still to be chosen. */
export function chosenFit(part) {
  const c = choiceOf(part);
  const symbol = c.symbol && lib.findSymbol(c.symbol);
  if (!symbol || !c.footprint) return null;
  const props = { ...part.props, footprint: c.footprint === NONE ? '' : c.footprint };
  return { symbol, props, value: c.fit?.value || part.mpn || symbol.name };
}
export const chosenSymbol = (part) => lib.findSymbol(choiceOf(part).symbol) || null;

const matching = {
  symbol: (words) => lib.search(words, null, 40, { approved: false }).filter((s) => !s.power).map((s) => ({ id: s.id, name: s.name, why: s._lib })),
  footprint: (words) => {
    const all = words.toLowerCase().split(/\s+/).filter(Boolean);
    const own = [...lib.allFootprints(), ...catalog()], ids = new Set(own.map((f) => f.id));
    return [...own, ...kicad.contents().footprints.filter((f) => !ids.has(f.id))].filter((f) => all.every((w) => (f.hay || `${f.id} ${f.description || ''}`.toLowerCase()).includes(w))).slice(0, 40).map((f) => ({ id: f.id, name: (f.name || f.id).split(':').pop(), why: '' }));
  },
};

/** The two choices with the reasons; `changed()` is called after each. */
export function fitFields(part, changed) {
  const c = choiceOf(part);
  if (!c.fit) suggest(part, c);
  const field = (kind, label, offered, extra = []) => {
    const more = c.words[kind].trim() ? matching[kind](c.words[kind]).filter((x) => !offered.some((o) => o.id === x.id)) : [];
    const known = [...offered, ...more, ...extra];
    if (c[kind] && !known.some((x) => x.id === c[kind])) known.push({ id: c[kind], name: c[kind].split(':').pop(), why: '' });
    const option = (x) => h('option', { value: x.id, selected: x.id === c[kind] }, x.name);
    const select = h('select', {
      'aria-label': label,
      onchange: async () => {
        const value = select.value;
        // One of KiCad's has to be read first.
        if (kind === 'symbol' ? !lib.findSymbol(value) : value !== NONE && !footprintByName(value)) {
          try { await (kind === 'symbol' ? lib.fetchSymbol(value) : lib.fetchFootprint(value)); } catch (err) { return fail(err); }
        }
        c[kind] = value;
        if (kind === 'symbol') suggest(part, c);
        changed();
      },
    }, h('option', { value: '', disabled: true, selected: !c[kind] }, offered.length || more.length ? 'Choose one' : 'Nothing in the library fits by itself'),
    known.map(option));
    const words = h('input', {
      value: c.words[kind], placeholder: `Look for another ${label.toLowerCase()}`, 'aria-label': `Look for another ${label.toLowerCase()}`, spellcheck: false,
      onchange: () => { c.words[kind] = words.value; changed(); },
      onkeydown: (e) => { e.stopPropagation(); if (e.key === 'Enter') { e.preventDefault(); words.blur(); } },
    });
    const why = known.find((x) => x.id === c[kind])?.why || (!c[kind] && offered.length ? `${offered[0].name}: ${offered[0].why}` : '');
    return h('div', { class: 'fit-field' }, h('span', { class: 'fit-label' }, label), select, why ? h('span', { class: 'muted' }, `${why[0].toUpperCase()}${why.slice(1)}.`) : null, words);
  };
  return [
    field('symbol', 'Symbol', c.fit.symbols),
    c.symbol ? field('footprint', 'Footprint', c.fit.footprints, [{ id: NONE, name: 'None yet, I choose it later', why: '' }]) : null,
  ];
}
