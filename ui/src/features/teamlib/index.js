// The library of a company or team: approved parts in the search, and marks on parts in a design that are
// not from it or are not as it has them. The library is in model.js, its dialog in dialog.js, and the
// comparison in check.js; the work is done by the core (electura-parts, `team.*`).

import { register, style, refresh, openDialog, helpButton, showPanel } from '../../shell.js';
import { state, on, emit, setMode, goTo, select, sheetAt, pathKey, currentSheet, symbolOf, selected, refOf } from '../../store.js';
import { h, toast, fail } from '../../ui.js';
import { centerOn } from '../../editor.js';
import { partBox, symBoxes, xfBox } from '../../geom.js';
import { isComponent } from '../../panels/fit.js';
import * as model from './model.js';
import { bringInLine, checked } from './check.js';
import { draw as drawDialog, open as openLibrary, refreshNow, when } from './dialog.js';
import { mount as mountChoice, open as openChoice } from './choose.js';

style(new URL('./teamlib.css', import.meta.url));

// ---- marks on the sheet -------------------------------------------------------------------------------------

const SETTING = 'electura.teamlib.marks';
let marks = true;
try { marks = localStorage.getItem(SETTING) !== 'off'; } catch { /* as if it was never set */ }
function setMarks(yes) {
  marks = yes;
  try { localStorage.setItem(SETTING, yes ? 'on' : 'off'); } catch { /* not kept, then */ }
  emit('draw');
}

/** A sign for each part on this sheet that there is something to say about, at its lower left: no text stands there. */
function drawMarks(ctx, { px, colors }) {
  const path = pathKey(), sheet = currentSheet();
  const css = getComputedStyle(document.documentElement);
  const of = new Map();
  for (const f of checked()?.findings || []) for (const s of f.sources) { const [at, id] = s.split('|'); if (at === path && !of.has(id)) of.set(id, f); }
  for (const part of of.size ? sheet.parts : []) {
    const f = of.get(part.id);
    if (!f) continue;
    // At the body and not at the ends of its pins.
    const sym = symbolOf(part), b = sym ? xfBox(part, symBoxes(sym, part.unit).body) : partBox(part), r = Math.max(4, 7 * px), x = b.x1 - r * 0.4, y = b.y2 + r * 0.4;
    ctx.fillStyle = css.getPropertyValue(f.severity === 'info' ? '--muted' : '--warn').trim();
    ctx.strokeStyle = colors.bg;
    ctx.lineWidth = Math.max(0.8, 1.5 * px);
    ctx.beginPath(); ctx.arc(x, y, r, 0, Math.PI * 2); ctx.fill(); ctx.stroke();
    // A book for what is not in it, two arrows for what differs from it, as lines that can be told apart when small.
    ctx.strokeStyle = colors.bg;
    ctx.lineWidth = r * 0.24;
    ctx.lineCap = 'round';
    ctx.beginPath();
    if (f.code === 'differs') { ctx.moveTo(x - r * 0.45, y - r * 0.22); ctx.lineTo(x + r * 0.45, y - r * 0.22); ctx.moveTo(x - r * 0.45, y + r * 0.22); ctx.lineTo(x + r * 0.45, y + r * 0.22); ctx.moveTo(x + r * 0.22, y - r * 0.55); ctx.lineTo(x - r * 0.22, y + r * 0.55); }
    else { ctx.moveTo(x, y - r * 0.5); ctx.lineTo(x, y + r * 0.1); ctx.moveTo(x, y + r * 0.5); ctx.lineTo(x, y + r * 0.5); }
    ctx.stroke();
  }
}

// ---- the list at the bottom --------------------------------------------------------------------------------------

/** Go to the next of the parts a finding is about. */
const looking = new Map();
function showParts(f) {
  const i = ((looking.get(f.message) ?? -1) + 1) % f.sources.length;
  looking.set(f.message, i);
  const [path, id] = f.sources[i].split('|'), steps = path.split('/').filter(Boolean);
  const part = sheetAt(steps)?.parts.find((p) => p.id === id);
  if (!part) return;
  setMode('schematic');
  goTo(steps);
  centerOn(part.x, part.y);
  select([id]);
}

const numbered = (refs) => !refs.some((r) => r.includes('?'));
const choice = (refs, query) => {
  if (!numbered(refs)) return toast('Number the parts first: those with a question mark cannot be told apart.');
  openDialog('team-part', refs, query);
};
/** What to look for when a part is chosen for these: the value they have. */
const valueOf = (source) => { const [path, id] = source.split('|'); return sheetAt(path.split('/').filter(Boolean))?.parts.find((p) => p.id === id)?.value || ''; };

function drawPanel(el) {
  const now = checked(), about = model.inUse();
  if (!about) return void el.replaceChildren();
  const findings = now?.findings || [];
  const button = (text, run, title = '') => h('button', { class: 'outline small', title, onclick: (e) => { e.stopPropagation(); Promise.resolve().then(run).catch(fail); } }, text);
  const all = findings.filter((f) => f.canTake && numbered(f.refs)).flatMap((f) => f.refs);
  el.replaceChildren(h('div', { class: 'teamlib-list-of-findings' },
    h('div', { class: 'teamlib-head' },
      h('span', {}, h('strong', {}, about.name), h('span', { class: 'muted' }, ` · read ${when(about.date)}`)),
      model.problem() ? h('span', { class: 'warn', title: model.problem() }, 'Could not be refreshed; this is the last copy.') : null,
      h('span', { class: 'spacer' }),
      h('label', { class: 'inline' }, h('input', { type: 'checkbox', checked: marks, onchange: (e) => setMarks(e.target.checked) }), 'Marks on the sheet'),
      all.length > 1 ? button('Bring all in line…', () => bringInLine({ refs: all })) : null,
      button('Refresh', refreshNow), button('Library…', () => openDialog('team-library')), helpButton('panel/team')),
    now && now.parts && !now.good && !findings.some((f) => f.number) ? h('p', { class: 'muted teamlib-none' }, 'No part of this design is from the library yet.') : null,
    now && !findings.length ? h('div', { class: 'empty' }, now.parts ? 'Every part is as the library has it.' : 'There are no parts yet.') : null,
    ...findings.map((f) => h('div', { class: 'row', onclick: () => showParts(f) },
      h('span', { class: 'dot ' + f.severity }), h('span', { class: 'name', style: 'white-space:normal' }, f.message),
      f.canTake ? button(f.code === 'without-number' ? 'Add the number…' : 'Bring in line…', () => (numbered(f.refs) ? bringInLine({ refs: f.refs }) : choice(f.refs))) : null,
      button('Choose a part…', () => choice(f.refs, f.number ? '' : valueOf(f.sources[0]))), helpButton(`finding/team/${f.code}`))),
  ));
}

function status() {
  const now = checked();
  if (!now) return { kind: 'none', badge: '…', text: '' };
  const warnings = now.findings.filter((f) => f.severity !== 'info').reduce((n, f) => n + f.refs.length, 0);
  return warnings ? { kind: 'warn', badge: String(warnings), text: `${warnings} ${warnings === 1 ? 'part' : 'parts'} to look at` } : { kind: 'ok', badge: '✓', text: `${now.good} of ${now.parts} from the library` };
}

/** Choose an approved part for what is selected on the sheet. */
function chooseForSelection() {
  const parts = selected().filter((s) => s.kind === 'parts' && isComponent(s.item)).map((s) => s.item);
  if (!parts.length) return toast('Select the parts on the sheet first.');
  choice([...new Set(parts.map((p) => refOf(p)))], parts[0].value);
}

// ---- set-up ---------------------------------------------------------------------------------------------------------

const used = () => !!model.inUse();
register({
  id: 'teamlib',
  menu: [
    { menu: 'file', group: 'import', label: 'Library of a company or team…', order: 0, action: () => openDialog('team-library') },
    { menu: 'tools', group: 'Library', label: 'Refresh the library', when: used, action: refreshNow },
    { menu: 'tools', group: 'Library', label: 'Parts against the library', when: used, action: () => showPanel('team') },
  ],
  commands: [
    { id: 'team-library', title: 'Use the library of a company or team', run: () => openDialog('team-library') },
    { id: 'team-choose', title: 'Choose an approved part for the selection', mode: 'schematic', when: used, run: chooseForSelection },
  ],
  dialogs: [
    { id: 'team-library', className: 'sheet-dialog teamlib-dialog', mount() {}, open: openLibrary },
    { id: 'team-part', className: 'sheet-dialog teamlib-dialog', mount: mountChoice, open: openChoice },
  ],
  panels: [{ id: 'team', side: 'bottom', title: 'Library', order: 5, when: used, draw: drawPanel, status, on: ['team'] }],
  overlays: [{ id: 'team', mode: 'schematic', when: () => marks && used(), draw: drawMarks }],
});

model.onLibrary(() => { drawDialog(); refresh(); });
on('project', () => looking.clear());
/** The last copy comes back after the window is there. */
export const ready = new Promise((done) => setTimeout(() => model.start().catch((err) => console.warn('The library is not available:', err)).then(done)));
