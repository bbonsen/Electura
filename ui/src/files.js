// The project as a file: new, open, save, autosave, and the schematic's imports and exports.

import { register } from './shell.js';
import { call } from './core.js';
import * as platform from './platform.js';
import { state, on, setProject, setMode, blankProject, serialize, configuration } from './store.js';
import { fitView } from './editor.js';
import { toast, fail } from './ui.js';

const AUTOSAVE = 'electura.autosave';

/** The project's name as the start of a file name. */
export const fileBase = () => (state.project.name || 'project').replace(/[^\w.-]+/g, '_');
/** The same with the configuration in view, for what differs from one to the other. */
const listBase = () => fileBase() + (configuration() ? '-' + configuration().name.replace(/[^\w.-]+/g, '_') : '');

let onSaved = () => {};

async function save(saveAs = false) {
  try {
    const name = state.file?.name || fileBase() + '.electura';
    const path = await platform.saveTextFile(name, serialize(), { path: saveAs ? null : state.file?.path, description: 'Electura project', ext: ['electura'] });
    if (!path) return;
    if (platform.isDesktop) state.file = { name: path.split(/[\\/]/).pop(), path };
    state.dirty = false;
    onSaved();
    toast('Saved.');
  } catch (err) {
    fail(err);
  }
}

async function confirmDiscard() {
  return !state.dirty || await platform.confirm('This project has changes that are not saved to a file. Continue without saving?');
}

async function open() {
  if (!await confirmDiscard()) return;
  try {
    const f = await platform.openTextFile('Electura project', ['electura', 'json']);
    if (!f) return;
    const project = JSON.parse(f.text);
    if (project.format !== 'electura-project' || !Array.isArray(project.sheets)) throw new Error('This file is not an Electura project.');
    setProject(project, { name: f.name, path: f.path });
    fitView();
  } catch (err) {
    fail(err);
  }
}

const openExample = (name) => async () => {
  if (!await confirmDiscard()) return;
  const res = await fetch(new URL(`../examples/${name}.electura`, import.meta.url));
  if (!res.ok) throw new Error('The example could not be loaded.');
  setProject(await res.json());
  fitView();
};

async function newProject() {
  if (!await confirmDiscard()) return;
  setProject(blankProject());
  fitView();
}

async function importKicadSchematic() {
  if (!await confirmDiscard()) return;
  const picked = await platform.openTextFiles('KiCad schematic (select the top sheet and its sub-sheets)', ['kicad_sch']);
  if (!picked.length) return;
  const files = Object.fromEntries(picked.map((f) => [f.name, f.text]));
  const res = call('import.kicadSchematic', { files });
  setProject(res.project);
  state.dirty = true;
  setMode('schematic');
  fitView();
  toast(res.warnings.length ? `Imported with ${res.warnings.length} notes: ${res.warnings.slice(0, 2).join(' ')}` : 'KiCad schematic imported.');
  if (res.warnings.length) console.warn('KiCad import notes:', res.warnings);
}

/** Run an export command on the project, as the configuration in view has it, and let the user save its text. */
export async function exportText(cmd, args, name, description, ext) {
  try {
    const text = call(cmd, { project: state.project, config: state.config, ...args });
    const path = await platform.saveTextFile(name, text, { description, ext: [ext] });
    if (path) toast(`Exported ${name}.`);
  } catch (err) {
    fail(err);
  }
}

async function exportKicadSchematic() {
  const files = call('export.kicadSchematic', { project: state.project });
  const n = await platform.saveTextFiles(files);
  if (n) toast(`Exported ${files.length} KiCad files.`);
}

// ---- autosave --------------------------------------------------------------------------------------

let saveTimer = 0;
function autosave() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(keep, 600);
}

/** Keep the project for next time, now. False when there is no room: the file on disk is what counts. */
function keep() {
  clearTimeout(saveTimer);
  try {
    localStorage.setItem(AUTOSAVE, JSON.stringify({ project: JSON.parse(serialize()), file: state.file, dirty: state.dirty }));
    return true;
  } catch { return false; }
}

/** Open what was being worked on last time, or an empty project. */
export function restoreLast() {
  let last = null;
  try { last = JSON.parse(localStorage.getItem(AUTOSAVE) || 'null'); } catch { last = null; }
  if (last?.project?.format !== 'electura-project') return setProject(blankProject());
  setProject(last.project, last.file || null);
  state.dirty = !!last.dirty;
}

// ---- set-up ----------------------------------------------------------------------------------------

/** `saved()` is called after every save. Returns { save, open } for the editors' shortcuts. */
export function initFiles({ saved }) {
  onSaved = saved;
  const exportBom = (style, suffix) => () => exportText('export.bomCsv', { style }, `${listBase()}-bom${suffix}.csv`, 'CSV', 'csv');
  const file = (group, label, action, key) => ({ menu: 'file', group, label, action, key });
  register({
    id: 'files',
    menu: [
      file('project', 'New project', newProject),
      file('project', 'Open…', open, 'Ctrl+O'),
      file('project', 'Open the example (555 blinker)', openExample('blinky')),
      file('project', 'Open the example with two layouts', openExample('configurations')),
      file('project', 'Save', () => save(false), 'Ctrl+S'),
      file('project', 'Save as…', () => save(true), 'Ctrl+Shift+S'),
      file('import', 'KiCad schematic…', importKicadSchematic),
      { ...file('export', 'Netlist for KiCad PCB (.net)', () => exportText('export.kicadNetlist', {}, listBase() + '.net', 'KiCad netlist', 'net')), order: -1 },
      { ...file('export', 'KiCad schematic (.kicad_sch)', exportKicadSchematic), order: -1 },
      { ...file('export', 'Bill of materials (.csv)', exportBom('generic', '')), order: 1 },
      { ...file('export', 'BOM for JLCPCB assembly (.csv)', exportBom('jlcpcb', '-jlcpcb')), order: 1 },
    ],
  });
  on('change', autosave);
  platform.onLeave(() => !keep() && state.dirty && 'This project has changes that are not saved to a file. Quit without saving?');
  window.addEventListener('beforeunload', (e) => { if (state.dirty && !platform.isDesktop) e.preventDefault(); });
  return { save, open };
}
