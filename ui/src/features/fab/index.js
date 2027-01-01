// Fabrication files: choose a board house, see what the check says, look at the files that were
// written, and save them. The core writes the files (`fab.*`); the preview shows what it reads back
// from them, not what is on the board.

import { register, style, openDialog, helpButton } from '../../shell.js';
import { state, mutate, replaceProject, setMode, showConfiguration } from '../../store.js';
import { call } from '../../core.js';
import { confirm, saveDataFile } from '../../platform.js';
import { h, icon, toast, fail } from '../../ui.js';
import { centerOnBoard } from '../../board/editor.js';
import { Preview, colorOf, layersOf } from './preview.js';

style(new URL('./fab.css', import.meta.url));

const ALL = '*';
const FORMATS = [['gerber', 'Gerber and drill files'], ['ipc2581', 'IPC-2581, one file']];
/** What the dialog shows. `config` is an id, ALL, or null for a project without configurations. */
const now = { format: 'gerber', config: null, reply: null, set: 0, tab: 'board', side: 'top', layers: [], hidden: new Map(), error: null };
let dialog = null;
let preview = null;
let houses = null;

const presets = () => (houses ||= call('fab.presets'));
const configurations = () => state.project.configurations || [];
const chosen = () => state.project.meta?.fab || 'generic';
const house = () => presets().find((p) => p.id === chosen().split('/')[0]) || presets().at(-1);

export const bytes = (base64) => Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));

/** The time here with its distance to UTC, as the files want it. */
export function stamp(d = new Date()) {
  const two = (n) => String(Math.floor(Math.abs(n))).padStart(2, '0');
  const off = -d.getTimezoneOffset();
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}T${two(d.getHours())}:${two(d.getMinutes())}:${two(d.getSeconds())}${off < 0 ? '-' : '+'}${two(off / 60)}:${two(off % 60)}`;
}

/** The rows of a CSV file. */
export function rows(text) {
  const out = [[]];
  for (const [, quoted, plain, end] of text.matchAll(/(?:"((?:[^"]|"")*)"|([^",\r\n]*))(,|\r?\n|$)/g)) {
    out.at(-1).push(quoted?.replaceAll('""', '"') ?? plain);
    if (end !== ',') out.push([]);
  }
  return out.filter((r) => r.length > 1 || r[0]);
}

const request = () => ({ project: state.project, format: now.format, date: stamp(), ...(now.config === ALL ? { all: true } : now.config ? { config: now.config } : {}) });

/** Write the files again and show them. */
function update() {
  try {
    now.reply = call('fab.export', request());
    now.error = null;
  } catch (err) {
    now.reply = null;
    now.error = String(err.message || err);
  }
  now.set = Math.min(now.set, Math.max((now.reply?.sets.length || 0) - 1, 0));
  readSet();
  draw();
}

const current = () => now.reply?.sets[now.set] || null;

function readSet() {
  now.layers = [];
  now.parts = null;
  const board = current()?.uploads.find((u) => u.kind === 'board');
  if (!board) return;
  const { files, parts } = call('fab.read', { data: board.data });
  Object.assign(now, { files, parts });
  const count = now.files.filter((f) => f.image?.attributes.FileFunction?.[0] === 'Copper').length;
  now.layers = layersOf(now.files, count).map((l) => ({ ...l, count, visible: now.hidden.get(l.title) ?? l.visible }));
}

/** The house is a fact about the project, so it goes with the file and can be undone. */
function choose(name) {
  if (name !== chosen()) mutate((p) => { p.meta = { ...(p.meta || {}), fab: name }; });
  update();
}

function useRules() {
  const config = now.config === ALL ? configurations()[now.set]?.id : now.config;
  const { project, changes } = call('fab.rules', { project: state.project, ...(config ? { config } : {}) });
  if (!changes.length) return toast('The board already keeps to these limits.');
  replaceProject(project);
  update();
  toast(`Changed: ${changes.join('; ')}. Undo takes it back.`);
}

const SAVE = { zip: ['Archive', ['zip']], csv: ['Table', ['csv']], xml: ['IPC-2581', ['xml']] };

async function save(file, sets) {
  const errors = sets.reduce((n, s) => n + s.report.errors, 0);
  if (errors && !await confirm(`The check found ${errors} ${errors === 1 ? 'error' : 'errors'}. A board made from these files may not work. Save them anyway?`)) return;
  const [description, ext] = SAVE[file.name.split('.').pop()];
  const path = await saveDataFile(file.name, bytes(file.data), { description, ext });
  if (path) toast(`Saved ${file.name}.`);
}

const act = (fn) => async () => { try { await fn(); } catch (err) { fail(err); } };

async function saveAll() {
  // One file needs no archive around it.
  if (now.reply.sets.length === 1 && current().uploads.length === 1) return save(current().uploads[0], now.reply.sets);
  const { bundle, sets } = call('fab.export', { ...request(), bundle: true });
  await save(bundle, sets);
}

function goTo(issue) {
  const config = now.config === ALL ? configurations()[now.set] : configurations().find((c) => c.id === now.config);
  if (config && !showConfiguration(config.id)) return;
  dialog.close();
  setMode('board');
  centerOnBoard(issue.x, issue.y);
}

// ---- drawing -----------------------------------------------------------------------------------------

const select = (label, value, options, onchange) => h('label', { class: 'fab-pick' }, h('span', {}, label),
  h('select', { 'aria-label': label, onchange: (e) => onchange(e.target.value) }, options.map(([v, text]) => h('option', { value: v, selected: v === value }, text))));

function head() {
  const p = house();
  const configs = configurations();
  const service = current()?.service || p.services[0].id;
  return h('div', { class: 'dialog-head' },
    h('strong', { class: 'fab-title' }, 'Fabrication files'),
    select('Board house', p.id, presets().map((x) => [x.id, x.name]), choose),
    p.services.length > 1 ? select('Service', service, p.services.map((s) => [s.id, s.name]), (id) => choose(`${p.id}/${id}`)) : null,
    select('Format', now.format, FORMATS, (v) => { now.format = v; update(); }),
    configs.length ? select('Configuration', now.config, [...configs.map((c) => [c.id, c.name]), ...(configs.length > 1 ? [[ALL, 'All configurations']] : [])], (id) => { now.config = id; now.set = 0; update(); }) : null,
    h('span', { class: 'spacer' }),
    h('button', { class: 'outline', onclick: () => dialog.close() }, 'Close'), helpButton('dialog/fab'));
}

function checkList(set) {
  const { issues, errors, warnings, notes } = set.report;
  const count = (n, word) => `${n} ${word}${n === 1 ? '' : 's'}`;
  const summary = errors ? `Do not order yet: ${count(errors, 'error')}` : warnings ? `No errors, ${count(warnings, 'warning')}` : 'Nothing found';
  return h('section', {},
    h('h3', {}, h('span', { class: 'badge ' + (errors ? 'error' : warnings ? 'warn' : 'ok') }, errors || warnings || '✓'), summary),
    issues.map((i) => h('div', { class: 'with-help' }, h(i.x == null ? 'div' : 'button', { class: 'fab-issue', title: i.x == null ? null : 'Show it on the board', onclick: i.x == null ? null : () => goTo(i) },
      h('span', { class: 'dot ' + i.severity }), h('span', {}, i.message)), helpButton(`finding/fab/${i.code}`))),
    notes.map((n) => h('div', { class: 'fab-issue' }, h('span', { class: 'dot info' }), h('span', {}, n))));
}

function uploads(set) {
  const kb = (n) => (n < 1000 ? `${n} B` : `${(n / 1000).toFixed(n < 10000 ? 1 : 0)} kB`);
  return h('section', {}, h('h3', {}, set.uploads.length > 1 ? 'Files to upload' : 'File to upload'),
    set.uploads.map((u) => h('div', { class: 'fab-file' },
      h('div', {}, h('strong', {}, u.name), h('span', {}, `${u.about} · ${kb(u.size)}`)),
      h('button', { class: 'outline small', 'aria-label': `Save ${u.name}`, onclick: act(() => save(u, [set])) }, 'Save'))));
}

function facts() {
  const p = house();
  const service = p.services.find((s) => s.id === current()?.service) || p.services[0];
  return [
    Object.keys(service.limits).length ? h('section', {}, h('h3', {}, 'Design rules'),
      h('p', {}, `Give the board the smallest sizes of ${p.name}, "${service.name}", so that the check on the board uses them while you work.`),
      h('button', { class: 'outline small', onclick: act(useRules) }, 'Use these rules')) : null,
    h('details', {}, h('summary', {}, 'Not confirmed: look at this yourself'), h('ul', {}, p.unconfirmed.map((t) => h('li', {}, t)))),
    p.sources.length ? h('details', {}, h('summary', {}, 'Where these facts come from'),
      h('ul', {}, p.sources.map((s) => h('li', {}, s.facts, h('span', { class: 'fab-source' }, `${s.url} · read ${s.read}${s.dated ? `, page of ${s.dated}` : ''}`))))) : null,
  ];
}

function layerList() {
  const box = (l) => h('label', { class: 'fab-layer', title: l.name },
    h('input', { type: 'checkbox', checked: l.visible, onchange: (e) => { l.visible = e.target.checked; now.hidden.set(l.title, l.visible); preview.draw(); } }),
    h('span', { class: 'fab-swatch', style: `background:${colorOf(l)}` }), h('span', { class: 'fab-name' }, l.title),
    l.image.items.length ? null : h('span', { class: 'fab-none' }, 'empty'));
  const broken = now.files?.filter((f) => f.error || f.image?.notes.length) || [];
  return h('div', { class: 'fab-layers' }, now.layers.map(box),
    broken.map((f) => h('div', { class: 'fab-issue' }, h('span', { class: 'dot error' }), h('span', {}, `${f.name}: ${f.error || f.image.notes.join('; ')}`))));
}

const table = (titles, lines) => h('div', { class: 'fab-table' }, h('table', {},
  h('thead', {}, h('tr', {}, titles.map((t) => h('th', {}, t)))),
  h('tbody', {}, lines.map((r) => h('tr', { class: r.missing ? 'missing' : '' }, r.map((v) => h('td', {}, v)))))));

function list(upload) {
  const [titles, ...lines] = rows(new TextDecoder().decode(bytes(upload.data)));
  return table(titles, lines);
}

/** The parts as the one file has them, with those that are not fitted. */
export function partRows(parts) {
  const order = (p) => ['MPN', 'LCSC', 'Mouser', 'Digi-Key'].map((k) => p.facts.find((f) => f[0] === k)?.[1]).find(Boolean) || '';
  const sorted = [...parts].sort((a, b) => a.ref.localeCompare(b.ref, 'en', { numeric: true }));
  return sorted.map((p) => Object.assign([p.ref, p.fitted ? 'yes' : 'not fitted', p.value, p.package, order(p), p.bottom ? 'bottom' : 'top',
    p.at[0].toFixed(2), p.at[1].toFixed(2), `${+p.rotation.toFixed(2)}°`], { missing: !p.fitted }));
}

function look(set) {
  const tables = set.uploads.filter((u) => u.kind !== 'board');
  const names = { bom: 'Parts list', placement: 'Placement' };
  const tabs = [['board', 'Board'], ...(now.parts ? [['parts', 'Parts']] : []), ...tables.map((u) => [u.name, names[u.kind] + (/-(top|bottom)\.csv$/.exec(u.name)?.[1].replace(/^/, ', ') || '')])];
  if (!tabs.some((t) => t[0] === now.tab)) now.tab = 'board';
  const seg = (list, value, pick) => h('div', { class: 'seg' }, list.map(([v, text]) => h('button', { class: v === value ? 'active' : '', onclick: () => { pick(v); draw(); } }, text)));
  const onBoard = now.tab === 'board';
  const place = h('span', { class: 'muted fab-place' });
  const bar = h('div', { class: 'fab-bar' }, seg(tabs, now.tab, (v) => { now.tab = v; }), h('span', { class: 'spacer' }), onBoard ? place : null,
    onBoard ? seg([['top', 'From above'], ['bottom', 'From below']], now.side, (v) => { now.side = v; }) : null,
    onBoard ? h('button', { class: 'icon', title: 'Fit the board in the window', 'aria-label': 'Fit the board in the window', onclick: () => preview.fit() }, icon('fit')) : null);
  if (now.tab === 'parts') return h('div', { class: 'fab-look' }, bar, table(['Name', 'Fitted', 'Value', 'Package', 'Order number', 'Side', 'X in mm', 'Y in mm', 'Turned'], partRows(now.parts)));
  if (!onBoard) return h('div', { class: 'fab-look' }, bar, list(tables.find((u) => u.name === now.tab)));
  preview.onMove = (text) => { place.textContent = text; };
  return h('div', { class: 'fab-look' }, bar, h('div', { class: 'fab-view' }, preview.canvas, layerList()));
}

function draw() {
  const set = current();
  const sets = now.reply?.sets || [];
  const scroll = dialog.querySelector('.fab-side')?.scrollTop || 0;
  dialog.replaceChildren(head(), set
    ? h('div', { class: 'fab-body' },
      h('div', { class: 'fab-side' },
        sets.length > 1 ? h('section', {}, h('h3', {}, 'Configurations'), sets.map((s, i) => h('button', { class: 'fab-set' + (i === now.set ? ' active' : ''), onclick: () => { now.set = i; readSet(); draw(); } },
          h('span', { class: 'dot ' + (s.report.errors ? 'error' : s.report.warnings ? 'warning' : 'ok') }), h('span', {}, configurations()[i]?.name || s.name)))) : null,
        checkList(set), uploads(set), facts()),
      look(set))
    : h('div', { class: 'empty' }, now.error || 'There is nothing to write.'),
  h('div', { class: 'dialog-foot' },
    h('span', { class: 'muted' }, set ? (set.uploads.length > 1 ? 'The picture is read back from the files.' : 'The picture is read back from the file.') + ' Electura sends nothing: what you upload is up to you.' : ''),
    h('span', { class: 'spacer' }),
    set ? h('button', { class: 'primary', onclick: act(saveAll) }, sets.length > 1 ? 'Save all configurations' : set.uploads.length > 1 ? 'Save everything in one archive' : 'Save the file') : null));
  const side = dialog.querySelector('.fab-side');
  if (side) side.scrollTop = scroll;
  if (set && now.tab === 'board') preview.show(now.layers, now.side);
}

function open() {
  if (!state.project.board) return toast('There is no board yet. Open the board and place the components first.');
  if (now.config !== ALL || configurations().length < 2) now.config = state.config;
  preview.view = null; // start with the whole board
  openDialog('fab');
  update();
}

register({
  id: 'fab',
  menu: [{ menu: 'file', group: 'export', label: 'Fabrication files…', action: open }],
  dialogs: [{
    id: 'fab', className: 'sheet-dialog fab-dialog',
    mount: (el) => { dialog = el; preview = new Preview(h('canvas', { class: 'fab-canvas', 'aria-label': 'What the files show' })); },
  }],
});
