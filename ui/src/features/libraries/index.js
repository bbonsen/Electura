// KiCad's libraries: take them into use, see what is in use, and stop. The desktop app finds an
// installed KiCad, and can download the libraries after the user has seen their terms; a browser gets
// a folder from the user. What is done with them is in `kicad/index.js`.

import { register, style, refresh, openDialog, helpButton } from '../../shell.js';
import { h, toast, fail } from '../../ui.js';
import { isDesktop, confirm } from '../../platform.js';
import * as kicad from '../../kicad/index.js';

style(new URL('./libraries.css', import.meta.url));

/** The dialog, what it shows ('state' or 'terms'), and what is going on: { text, done?, all? }. */
let dialog = null, view = 'state', busy = null, now = null;
let wantModels = true;

const number = (n) => n.toLocaleString('en');
const megabytes = (n) => `${(n / 1e6).toFixed(n < 1e8 ? 1 : 0)} MB`;
const isMac = /Mac/.test(globalThis.navigator?.platform || '');
/** Where the folder is when KiCad was installed in the usual way. */
const USUAL = isMac ? '/Applications/KiCad/KiCad.app/Contents/SharedSupport' : /Win/.test(globalThis.navigator?.platform || '') ? 'C:\\Program Files\\KiCad\\10.0\\share\\kicad' : '/usr/share/kicad';

async function open(el) {
  dialog = el;
  view = 'state';
  draw();
  try { now = await kicad.state(); } catch (err) { fail(err); }
  draw();
  // So that it can say how much there is.
  if (now?.used && !kicad.isReady()) await run('Reading what is in them…', () => kicad.load());
}

/** Do something that takes long, with the dialog saying so. */
async function run(text, work, done = null) {
  if (busy) return;
  busy = { text };
  draw();
  let result;
  try {
    result = await work();
    now = await kicad.state();
    if (done && result) toast(done());
    view = 'state';
  } catch (err) {
    if (!/Stopped\./.test(String(err?.message || err))) fail(err);
    now = await kicad.state().catch(() => now);
  } finally {
    busy = null;
    draw();
    refresh();
  }
}

const here = () => { const c = kicad.contents(); return `${number(c.entries.length)} symbols and ${number(c.footprints.length)} footprints can be found in the library now.`; };
const use = (path) => run('Reading the libraries…', () => kicad.use(path), here);

function pickFolder() {
  const input = h('input', { type: 'file' });
  input.webkitdirectory = true;
  input.onchange = () => {
    if (!input.files.length) return;
    void run('Reading the folder…', () => kicad.useFolder(input.files, (done, all) => { busy = { text: `Reading the libraries: ${done} of ${all}`, done, all }; draw(); }), here);
  };
  input.click();
}

async function stop() {
  const { used } = now;
  const what = used.kind === 'downloaded' ? 'The downloaded files are deleted.' : used.kind === 'copied' ? 'The copy in this browser is deleted; KiCad’s own folder stays.' : 'The folder itself stays as it is.';
  if (!await confirm(`Stop using KiCad’s libraries? ${what} Designs keep the symbols and footprints they use.`)) return;
  await run('Removing them…', () => kicad.forget());
}

// ---- what the dialog says ----------------------------------------------------------------------------------

function inUse(used) {
  const c = kicad.contents();
  const from = { installed: 'from the KiCad on this computer', chosen: 'from a folder of yours', downloaded: 'downloaded from KiCad', copied: 'copied into this browser' }[used.kind];
  const models = used.modelsOnline ? 'The 3D model of a part is fetched from gitlab.com when a board first needs it.'
    : isDesktop ? (used.models ? '3D models are read from the same folder.' : 'There are no 3D models in this folder; simple bodies stand in.')
      : kicad.hasModels() ? '3D models are read from the folder until this page is closed. Those a board has shown stay in this browser.'
        : 'A browser forgets the folder when the page is closed. 3D models that were shown before are still here; choose the folder again for others.';
  return [
    h('p', {}, h('strong', {}, `KiCad’s libraries${used.version ? ` ${used.version}` : ''} are in use`), `, ${from}.`),
    h('p', { class: 'libraries-path' }, used.path),
    kicad.isReady() ? h('p', {}, `${number(c.entries.length)} symbols in ${number(c.libraries.length)} libraries, ${number(c.footprints.length)} footprints in ${number(c.footprintLibraries.length)}. They are in the search of components and of footprints.`) : null,
    used.skipped?.length ? h('p', { class: 'warn' }, `Could not be read: ${used.skipped.slice(0, 8).join(', ')}${used.skipped.length > 8 ? ` and ${used.skipped.length - 8} more` : ''}.`) : null,
    h('p', { class: 'muted' }, models),
  ];
}

function offer() {
  const about = h('p', {}, 'KiCad comes with more than 20,000 symbols, 15,000 footprints and 7,000 3D models. Electura can search them together with its own. They stay on this computer, and a design keeps a copy of the symbols and footprints it uses.');
  if (!isDesktop) {
    return [about,
      h('p', {}, 'Choose the folder KiCad has them in. Usually that is:'), h('p', { class: 'libraries-path' }, USUAL),
      isMac ? h('p', { class: 'muted' }, 'It is inside the KiCad app, where a click does not lead. In the window that opens press ⇧⌘G and paste this path.') : null,
      h('p', { class: 'muted' }, 'The browser may call this an upload. Nothing leaves this computer: the symbols and footprints are copied into the store of this browser, which takes about half a minute.'),
      h('p', { class: 'muted' }, 'Downloading them without having KiCad is possible only in the desktop app. In a browser you can download them from kicad.org yourself, and choose the folder here.')];
  }
  const found = now?.found || [];
  return [about,
    ...found.map((f, i) => h('div', { class: 'libraries-found' }, h('div', {}, h('strong', {}, `KiCad${f.version ? ` ${f.version}` : ''} is on this computer`), h('p', { class: 'libraries-path' }, f.path)),
      h('button', { class: i ? 'outline' : 'primary', disabled: !!busy, onclick: () => use(f.path) }, 'Use its libraries'))),
    found.length ? null : h('p', {}, 'KiCad was not found in its usual place. Choose the folder its libraries are in, or download them.')];
}

/** The terms of the libraries, before anything is downloaded. */
function terms() {
  return [
    h('p', {}, 'Electura will download KiCad’s symbols and footprints, release ', h('strong', {}, now.release), ', from ', h('strong', {}, now.source.replace('https://', '')), '. That is some tens of megabytes, and takes about 400 MB here once unpacked. The site sees the address of your connection, as with any download.'),
    h('h3', {}, 'Terms of the libraries'),
    h('div', { class: 'libraries-terms', tabIndex: 0 },
      h('p', {}, 'KiCad’s libraries are made by the KiCad library team and its contributors. They are licensed under the Creative Commons Attribution-ShareAlike 4.0 International licence (creativecommons.org/licenses/by-sa/4.0/legalcode), with the following exception:'),
      h('p', {}, 'To the extent that the creation of electronic designs that use ‘Licensed Material’ can be considered to be ‘Adapted Material’, then the copyright holder waives article 3 of the license with respect to these designs and any generated files which use data provided as part of the ‘Licensed Material’.'),
      h('p', {}, 'You are free to use the library data in your own projects without the obligation to share your project files under this or any other license agreement. However, if you wish to distribute these libraries, or parts thereof (including in modified form) as a collection then the exception above does not apply.'),
      h('p', {}, 'These libraries are provided in the hope that they will be useful, but are provided without warranty of any kind, express or implied. Do not rely upon any information found in them without independent verification.'),
      h('p', {}, 'The full text comes with the download, and is at www.kicad.org/libraries/license.')),
    h('label', { class: 'inline libraries-models' }, h('input', { type: 'checkbox', checked: wantModels, disabled: !!busy, onchange: (e) => { wantModels = e.target.checked; } }),
      h('span', {}, 'Also fetch the 3D model of a part when a board first needs it. All of them together would be several gigabytes. The site then sees which packages you use.')),
  ];
}

function draw() {
  if (!dialog) return;
  const used = now?.used;
  const button = (text, action, kind = 'outline') => h('button', { class: kind, disabled: !!busy, onclick: action }, text);
  const close = h('button', { onclick: () => dialog.close() }, 'Close');
  const buttons = view === 'terms'
    ? [button('Back', () => { view = 'state'; draw(); }), h('span', { class: 'spacer' }),
      busy ? h('button', { class: 'outline', onclick: () => void kicad.stopDownload() }, 'Stop') : button('Accept and download', () => void download(), 'primary')]
    : [
      used ? button('Stop using them…', () => void stop()) : null,
      isDesktop && !used ? button('Download them…', () => { view = 'terms'; draw(); }) : null,
      h('span', { class: 'spacer' }), close,
      isDesktop ? button(used ? 'Choose another folder…' : 'Choose a folder…', () => use(null)) : button(used ? 'Choose the folder again…' : 'Choose the folder…', pickFolder, used ? 'outline' : 'primary'),
    ];
  dialog.replaceChildren(
    h('div', { class: 'dialog-head' }, h('strong', {}, view === 'terms' ? 'Download KiCad’s libraries' : 'KiCad’s libraries'), h('span', { class: 'spacer' }), helpButton('dialog/kicad-libraries')),
    h('div', { class: 'libraries-body' }, (now ? (view === 'terms' ? terms() : used ? inUse(used) : offer()) : [h('p', { class: 'muted' }, 'Looking for KiCad…')]),
      busy ? h('div', { class: 'libraries-busy', role: 'status' }, h('progress', busy.all ? { max: busy.all, value: busy.done } : {}), h('span', {}, busy.text)) : null),
    h('div', { class: 'dialog-foot' }, buttons),
  );
}

const download = () => run('Downloading…', () => kicad.download(wantModels), here);

void kicad.onProgress(({ what, done, all }) => {
  if (!busy) return;
  busy = what === 'index' ? { text: `Reading the libraries: ${done} of ${all}`, done, all } : { text: `Downloading the ${what}: ${megabytes(done)}` };
  draw();
});

register({
  id: 'libraries',
  menu: [{ menu: 'file', group: 'import', label: 'KiCad’s libraries…', order: 0, action: () => openDialog('kicad-libraries') }],
  commands: [{ id: 'kicad-libraries', title: 'Use KiCad’s libraries', run: () => openDialog('kicad-libraries') }],
  dialogs: [{ id: 'kicad-libraries', className: 'sheet-dialog libraries-dialog', mount() {}, open: (el) => void open(el) }],
});
