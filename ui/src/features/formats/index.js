// Designs of other programs, in and out of the File menu. What is the same for each program is here;
// a program is one description, in a file of its own beside this one (eagle.js). To add one, write such
// a file and put it in FORMATS.
//
// A description has:
//   name       what the program is called
//   design     { ext, pick, command }: the files of a design, the question in the file dialog, and the
//              command that makes a project of { files: { name: text } }
//   board      optional: { ext, command }: a board alone, which takes the place of that of the project
//   library    { ext, command }: symbols and footprints
//   exports    [{ label, run() }]: run gives { files: [{ name, text }], warnings }
//   read, save optional: as openTextFiles and saveTextFiles, for a program whose files are not text
//   as         optional: what the library command calls the contents of a file, when that is not text

import { register, style, openDialog } from '../../shell.js';
import { call } from '../../core.js';
import * as platform from '../../platform.js';
import * as lib from '../../library.js';
import { state, setProject, setMode, mutate, learnIds, wholeProject } from '../../store.js';
import { fitView } from '../../editor.js';
import { fitBoard } from '../../board/editor.js';
import { h, toast, fail } from '../../ui.js';
import eagle from './eagle.js';
import altium from './altium.js';

style(new URL('./formats.css', import.meta.url));

const FORMATS = [eagle, altium];

const count = (n, one, many = one + 's') => `${n} ${n === 1 ? one : many}`;
const guarded = (fn) => () => fn().catch(fail);
const stem = (name) => name.replace(/\.[^.]*$/, '');

/** Tell what was done; when something could not be carried over, in a dialog to read. */
function report(title, summary, notes) {
  if (!notes.length) return toast(summary);
  openDialog('formats', { title, summary, notes });
}

const pick = (format, question, ext) => (format.read || platform.openTextFiles)(question, ext);

// ---- in ------------------------------------------------------------------------------------------

async function openDesign(format) {
  if (state.dirty && !await platform.confirm('This project has changes that are not saved to a file. Continue without saving?')) return;
  const files = await pick(format, format.design.pick, format.design.ext);
  if (!files.length) return;
  const { project, warnings } = call(format.design.command, { files: Object.fromEntries(files.map((f) => [f.name, f.text])) });
  setProject(project);
  state.dirty = true;
  setMode('schematic');
  fitView();
  const parts = project.board?.components?.length;
  report(`${format.name} design opened`, `${project.name}: ${count(project.sheets.length, 'sheet')}, ${project.board ? `a board with ${count(parts, 'component')}` : 'no board'}.`, warnings);
}

async function replaceBoard(format) {
  const [file] = await pick(format, `${format.name} board`, format.board.ext);
  if (!file) return;
  const { project, warnings } = call(format.board.command, { project: state.project, text: file.text });
  mutate((p) => {
    p.board = project.board;
    p.footprints = project.footprints || {};
  });
  learnIds(state.project);
  setMode('board');
  fitBoard();
  report(`Board from ${format.name}`, `The board of ${file.name} has taken the place of the one in the project, with ${count(project.board.components.length, 'component')}.`, warnings);
}

async function addLibrary(format) {
  const files = await pick(format, `${format.name} libraries`, format.library.ext);
  if (!files.length) return;
  const notes = [], made = [];
  for (const f of files) {
    const name = stem(f.name);
    const { symbols, footprints, warnings } = call(format.library.command, { [format.as || 'text']: f.text, name });
    if (footprints.length) await lib.addFootprintLibrary(name, footprints);
    if (symbols.length) await lib.addToLibrary(name, symbols);
    made.push(`${name}: ${count(symbols.length, 'component')} and ${count(footprints.length, 'footprint')}`);
    notes.push(...warnings.map((w) => (files.length > 1 ? `${name}: ${w}` : w)));
  }
  report(`${format.name} library`, `Added to your library. ${made.join('. ')}.`, notes);
}

// ---- out -----------------------------------------------------------------------------------------

async function save(format, run) {
  const { files, warnings } = run(wholeProject());
  if (!await (format.save || platform.saveTextFiles)(files)) return;
  const names = new Intl.ListFormat('en').format(files.map((f) => f.name));
  report(`Exported for ${format.name}`, `Exported ${names}.${files.length > 1 ? ' Keep them in one folder.' : ''}`, warnings);
}

// ---- set-up --------------------------------------------------------------------------------------

function fill(dialog, { title, summary, notes }) {
  dialog.replaceChildren(
    h('div', { class: 'dialog-head' }, h('strong', {}, title)),
    h('div', { class: 'formats-body' }, h('p', {}, summary), h('ul', {}, notes.map((n) => h('li', {}, n)))),
    h('div', { class: 'dialog-foot' }, h('span', { class: 'spacer' }), h('button', { class: 'primary', onclick: () => dialog.close() }, 'Close')),
  );
}

const entry = (group, label, action) => ({ menu: 'file', group, label, action: guarded(action), order: 1 });
register({
  id: 'formats',
  menu: FORMATS.flatMap((f) => [
    entry('import', `${f.name} schematic and board…`, () => openDesign(f)),
    ...(f.board ? [entry('import', `${f.name} board (replaces the board)…`, () => replaceBoard(f))] : []),
    entry('import', `${f.name} library…`, () => addLibrary(f)),
    ...f.exports.map((x) => entry('export', x.label, () => save(f, x.run))),
  ]),
  dialogs: [{ id: 'formats', className: 'sheet-dialog formats-dialog', mount() {}, open: fill }],
});
