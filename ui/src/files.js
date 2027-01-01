// The project as a file: new, open, save, autosave, and the schematic's imports and exports.

import { register } from './shell.js';
import { call } from './core.js';
import * as platform from './platform.js';
import { state, on, emit, tabs, currentTab, openProject, addTab, showTab, closeTab, blankProject, serialize, configuration } from './store.js';
import { fitView } from './editor.js';
import { toast, fail } from './ui.js';

/** What is open is kept in the browser's store: a list of the tabs, and each project by itself. */
const OPEN = 'electura.tabs';
const KEPT = 'electura.tab.';
/** From when there was one project. */
const BEFORE = 'electura.autosave';

/** The project's name as the start of a file name. */
export const fileBase = () => (state.project.name || 'project').replace(/[^\w.-]+/g, '_');
/** The same with the configuration in view, for what differs from one to the other. */
const listBase = () => fileBase() + (configuration() ? '-' + configuration().name.replace(/[^\w.-]+/g, '_') : '');

async function save(saveAs = false) {
  // While the dialog is open the user may go on, or to another project.
  const tab = currentTab(), text = serialize();
  try {
    const name = state.file?.name || fileBase() + '.electura';
    const path = await platform.saveTextFile(name, text, { path: saveAs ? null : state.file?.path, description: 'Electura project', ext: ['electura'] });
    if (!path) return;
    if (platform.isDesktop) tab.file = { name: path.split(/[\\/]/).pop(), path };
    tab.dirty = serialize(tab.project) !== text;
    autosave(tab);
    emit('tabs');
    toast('Saved.');
  } catch (err) {
    fail(err);
  }
}

/** Close a project; the user is asked before changes are lost. */
export async function close(tab = currentTab()) {
  showTab(tab);
  if (tab.dirty && !await platform.confirm(`“${tab.project.name}” has changes that are not saved to a file. Close it without saving?`)) return;
  closeTab(tab);
}

async function open() {
  try {
    const f = await platform.openTextFile('Electura project', ['electura', 'json']);
    if (!f) return;
    const project = JSON.parse(f.text);
    if (project.format !== 'electura-project' || !Array.isArray(project.sheets)) throw new Error('This file is not an Electura project.');
    const there = f.path && tabs().find((t) => t.file?.path === f.path);
    if (there) { showTab(there); toast(`${f.name} is open already.`); return; }
    openProject(project, { file: { name: f.name, path: f.path } });
    fitView();
  } catch (err) {
    fail(err);
  }
}

const openExample = (name) => async () => {
  const res = await fetch(new URL(`../examples/${name}.electura`, import.meta.url));
  if (!res.ok) throw new Error('The example could not be loaded.');
  openProject(await res.json());
  fitView();
};

export function newProject() {
  openProject(blankProject());
  fitView();
}

async function importKicadSchematic() {
  const picked = await platform.openTextFiles('KiCad schematic (select the top sheet and its sub-sheets)', ['kicad_sch']);
  if (!picked.length) return;
  const files = Object.fromEntries(picked.map((f) => [f.name, f.text]));
  const res = call('import.kicadSchematic', { files });
  openProject(res.project, { dirty: true });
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
const unkept = new Set();
/** Whether the project from before there were tabs has one. */
let moved = false;
function autosave(tab = currentTab()) {
  unkept.add(tab);
  clearTimeout(saveTimer);
  saveTimer = setTimeout(keep, 600);
}

function write(key, value) {
  try { localStorage.setItem(key, JSON.stringify(value)); return true; } catch { return false; }
}

/** Keep what is open for next time, now. What there is no room for stays in `unkept`: its file on disk is what counts. */
function keep() {
  clearTimeout(saveTimer);
  for (const t of unkept) {
    if (!tabs().includes(t) || write(KEPT + t.id, { project: JSON.parse(serialize(t.project)), file: t.file, dirty: t.dirty })) unkept.delete(t);
  }
  if (write(OPEN, { order: tabs().map((t) => t.id), front: currentTab().id }) && !unkept.size && moved) localStorage.removeItem(BEFORE);
}

function kept(key) {
  try {
    const last = JSON.parse(localStorage.getItem(key) || 'null');
    return last?.project?.format === 'electura-project' ? last : null;
  } catch { return null; }
}

/** Open what was being worked on last time, or an empty project. */
export function restoreLast() {
  let list = null;
  try { list = JSON.parse(localStorage.getItem(OPEN) || 'null'); } catch { list = null; }
  // One that is not in the list was open in another window, or the list could not be written.
  const all = Object.keys(localStorage).filter((k) => k.startsWith(KEPT)).map((k) => k.slice(KEPT.length));
  const order = [...new Set([...(list?.order || []), ...all])];
  const found = order.map((id) => [id, kept(KEPT + id)]).filter(([, last]) => last);
  const before = kept(BEFORE);
  if (before) found.push([undefined, before]);
  let front = null;
  for (const [id, last] of found) {
    try {
      const tab = addTab(last.project, { id, file: last.file || null, dirty: !!last.dirty });
      if (!front || id === list?.front) front = tab;
      if (!id) { moved = true; unkept.add(tab); }
    } catch (err) {
      console.error(`The project kept as "${id}" could not be opened:`, err);
    }
  }
  if (front) showTab(front); else openProject(blankProject());
}

/** Forget what was kept of projects that were closed. */
function forgetClosed() {
  const ids = new Set(tabs().map((t) => t.id));
  for (const id of known) if (!ids.has(id)) localStorage.removeItem(KEPT + id);
  known = ids;
  autosave();
}
let known = new Set();
const fitted = new WeakSet();

/** What would be lost if Electura closed now, as a question; null when nothing would. */
function leaving() {
  keep();
  const lost = [...unkept].filter((t) => t.dirty).map((t) => `“${t.project.name}”`);
  if (!lost.length) return null;
  return `${new Intl.ListFormat('en').format(lost)} ${lost.length > 1 ? 'have' : 'has'} changes that are not saved to a file. Quit without saving?`;
}

// ---- set-up ----------------------------------------------------------------------------------------

/** Returns { save, open } for the editors' shortcuts. */
export function initFiles() {
  const exportBom = (style, suffix) => () => exportText('export.bomCsv', { style }, `${listBase()}-bom${suffix}.csv`, 'CSV', 'csv');
  const file = (group, label, action, key) => ({ menu: 'file', group, label, action, key });
  register({
    id: 'files',
    menu: [
      file('project', 'New project', newProject, 'Ctrl+N'),
      file('project', 'Open…', open, 'Ctrl+O'),
      file('project', 'Open the example (555 blinker)', openExample('blinky')),
      file('project', 'Open the example with two layouts', openExample('configurations')),
      file('project', 'Save', () => save(false), 'Ctrl+S'),
      file('project', 'Save as…', () => save(true), 'Ctrl+Shift+S'),
      file('project', 'Close project', () => close(), 'Ctrl+W'),
      file('import', 'KiCad schematic…', importKicadSchematic),
      { ...file('export', 'Netlist for KiCad PCB (.net)', () => exportText('export.kicadNetlist', {}, listBase() + '.net', 'KiCad netlist', 'net')), order: -1 },
      { ...file('export', 'KiCad schematic (.kicad_sch)', exportKicadSchematic), order: -1 },
      { ...file('export', 'Bill of materials (.csv)', exportBom('generic', '')), order: 1 },
      { ...file('export', 'BOM for JLCPCB assembly (.csv)', exportBom('jlcpcb', '-jlcpcb')), order: 1 },
    ],
  });
  on('change', () => autosave());
  on('tabs', forgetClosed);
  // Each is seen for the first time some time after it was opened behind the others.
  on('project', () => { if (!fitted.has(currentTab())) { fitted.add(currentTab()); fitView(); } });
  platform.onLeave(leaving);
  window.addEventListener('beforeunload', (e) => { if (!platform.isDesktop && tabs().some((t) => t.dirty)) e.preventDefault(); });
  return { save, open };
}
