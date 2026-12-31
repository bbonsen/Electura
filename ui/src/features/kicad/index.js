// KiCad projects, net classes and footprint folders: what goes beyond a single schematic or board
// file, which files.js and board/index.js take care of. The work is done by crates/electura-kicad.

import { register, style, openDialog } from '../../shell.js';
import { call } from '../../core.js';
import * as platform from '../../platform.js';
import * as lib from '../../library.js';
import { state, setProject, setMode, mutate, learnIds, wholeProject } from '../../store.js';
import { fitView } from '../../editor.js';
import { h, toast, fail } from '../../ui.js';

style(new URL('./kicad.css', import.meta.url));

const base = (path) => path.split('/').pop();
const count = (n, one, many = one + 's') => `${n} ${n === 1 ? one : many}`;
const guarded = (fn) => () => fn().catch(fail);

/** Tell what an import did; when something could not be carried over, in a dialog to read. */
function report(title, summary, notes) {
  if (!notes.length) return toast(summary);
  openDialog('kicad', { title, body: [h('p', {}, summary), h('ul', {}, notes.map((n) => h('li', {}, n)))] });
}

// ---- projects ------------------------------------------------------------------------------------

/** The project files in a folder that have a schematic beside them: the top sheets. */
export function topSheets(files) {
  const names = new Set(files.map((f) => f.name));
  return files.filter((f) => f.name.endsWith('.kicad_pro')).map((f) => f.name.replace(/pro$/, 'sch')).filter((n) => names.has(n));
}

async function importProject() {
  if (state.dirty && !await platform.confirm('This project has changes that are not saved to a file. Continue without saving?')) return;
  const files = await platform.openTextFolder('Folder of a KiCad project', ['kicad_pro', 'kicad_sch', 'kicad_pcb', 'kicad_dru']);
  if (!files) return;
  if (!files.some((f) => f.name.endsWith('.kicad_sch'))) throw new Error('There is no KiCad schematic in this folder.');
  const tops = topSheets(files);
  if (tops.length < 2) return readProject(files, tops[0]);
  openDialog('kicad', {
    title: 'Several KiCad projects',
    body: [h('p', {}, 'Which one do you want to open?'), h('div', { class: 'kicad-choice' },
      tops.map((top) => h('button', { class: 'outline', onclick: guarded(async () => { document.getElementById('kicad').close(); readProject(files, top); }) }, top.replace(/\.kicad_sch$/, ''))))],
  });
}

function readProject(files, root) {
  const res = call('import.kicadProject', { files: Object.fromEntries(files.map((f) => [f.name, f.text])), ...(root ? { root } : {}) });
  setProject(res.project);
  state.dirty = true;
  setMode('schematic');
  fitView();
  const p = res.project;
  const boards = (p.board?.components?.length || p.board?.outline?.length ? 1 : 0) + (p.layouts?.length || 0);
  const what = [count(p.sheets.length, 'sheet'), boards ? count(boards, 'board') : 'no board', p.configurations?.length ? count(p.configurations.length, 'configuration') : ''].filter(Boolean).join(', ');
  report('KiCad project opened', `${p.name}: ${what}.`, res.warnings);
}

async function exportProject() {
  const files = call('export.kicadProject', { project: wholeProject() });
  if (await platform.saveTextFiles(files)) toast(`Exported ${count(files.length, 'KiCad file')}. Keep them in one folder.`);
}

// ---- rules ---------------------------------------------------------------------------------------

async function importRules() {
  const files = await platform.openTextFiles('KiCad project file, and its custom rules if it has any', ['kicad_pro', 'kicad_dru']);
  if (!files.length) return;
  const pro = files.find((f) => f.name.endsWith('.kicad_pro'));
  if (!pro) throw new Error('Choose the project file (.kicad_pro); the custom rules (.kicad_dru) can come with it.');
  const res = call('import.kicadRules', { project: state.project, text: pro.text, custom: files.find((f) => f.name.endsWith('.kicad_dru'))?.text ?? null });
  mutate((p) => { p.board = res.project.board; });
  learnIds(state.project);
  const { classes = {}, pairs = [] } = state.project.board.rules;
  const what = [count(Object.keys(classes).length, 'net class', 'net classes'), count(pairs.length, 'differential pair')].join(' and ');
  report('Design rules from KiCad', `The board has the design rules of ${base(pro.name)}, with ${what}.`, res.warnings);
}

// ---- footprints ----------------------------------------------------------------------------------

async function importFootprints() {
  const files = await platform.openTextFolder('KiCad footprint library (a .pretty folder)', ['kicad_mod']);
  if (!files) return;
  if (!files.length) throw new Error('There are no KiCad footprints (.kicad_mod) in this folder.');
  const { footprints, warnings } = call('import.kicadFootprints', { files: Object.fromEntries(files.map((f) => [f.name, f.text])) });
  const libraries = new Map();
  for (const fp of footprints) {
    const name = fp.id.split(':')[1];
    libraries.set(name, [...(libraries.get(name) || []), fp]);
  }
  for (const [name, list] of libraries) await lib.addFootprintLibrary(name, list);
  const from = libraries.size === 1 ? [...libraries.keys()][0] : count(libraries.size, 'library', 'libraries');
  report('KiCad footprints', `${count(footprints.length, 'footprint')} of ${from} ${footprints.length === 1 ? 'is' : 'are'} in your library.`, warnings);
}

// ---- set-up --------------------------------------------------------------------------------------

function fill(dialog, { title, body }) {
  dialog.replaceChildren(
    h('div', { class: 'dialog-head' }, h('strong', {}, title)),
    h('div', { class: 'kicad-body' }, body),
    h('div', { class: 'dialog-foot' }, h('span', { class: 'spacer' }), h('button', { class: 'primary', onclick: () => dialog.close() }, 'Close')),
  );
}

const entry = (group, label, action, order = 0) => ({ menu: 'file', group, label, action: guarded(action), order });
register({
  id: 'kicad',
  menu: [
    entry('import', 'KiCad project (a folder)…', importProject, -1),
    entry('import', 'KiCad net classes and design rules…', importRules),
    entry('import', 'KiCad footprint library (a folder)…', importFootprints),
    entry('export', 'KiCad project (all files)', exportProject, -2),
  ],
  dialogs: [{ id: 'kicad', className: 'sheet-dialog kicad-dialog', mount() {}, open: fill }],
});
