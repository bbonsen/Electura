// The dialog of the library: take one into use, see what is in use, refresh it, and stop.

import { refresh as redrawAll, helpButton, openDialog } from '../../shell.js';
import { h, toast, fail } from '../../ui.js';
import { isDesktop, confirm, saveTextFile } from '../../platform.js';
import { state } from '../../store.js';
import { call } from '../../core.js';
import * as model from './model.js';

/** Where a library can be: how the dialog offers it, and what it says of one in use. */
const KINDS = {
  folder: {
    title: 'A shared folder', button: 'Choose the folder…', from: 'from a folder',
    about: 'A folder on a server or one that a service keeps the same on all computers, with a table parts.csv and, if you like, symbols and footprints of your own.',
  },
  git: {
    title: 'A git repository', button: 'Use it…', from: 'from a git repository', address: 'https://github.com/owner/parts', desktop: true,
    about: 'The same files as in a shared folder, kept with git. Electura only reads it, and follows its main branch.',
    token: 'A repository that is not public wants a token that may read it. On GitHub you make one under Settings ▸ Developer settings ▸ Personal access tokens.',
  },
  database: {
    title: 'A database', button: 'Choose the file…', from: 'from a database', desktop: true,
    about: 'An SQLite file with the parts in its tables, or the .kicad_dbl file by which KiCad uses one. For a database on a server put a web service before it.',
  },
  web: {
    title: 'A web service', button: 'Use it…', from: 'from a web service', address: 'https://parts.example.com/kicad-api/v1',
    about: 'One in the format of KiCad’s HTTP libraries. The address is what KiCad calls root_url, with the version.',
    token: 'You get the token from who runs the service.',
  },
};
const kinds = () => Object.entries(KINDS).filter(([, k]) => isDesktop || !k.desktop);

let dialog = null, busy = '', said = '';
/** Addresses that were typed, by kind, and the library that waits for a token: { where, work, why }. */
const typed = {};
let waiting = null;
/** Of a web service that is being read: stops it. */
let stopper = null;

const number = (n) => n.toLocaleString('en');
const many = (n, word) => `${number(n)} ${word}${n === 1 ? '' : 's'}`;
export const when = (date) => new Date(date).toLocaleString('en-GB', { dateStyle: 'medium', timeStyle: 'short' });

/** '2 parts are new, 1 changed', or that nothing did. */
export function changesInWords(changes) {
  if (!changes) return '';
  const { added, changed, removed } = changes;
  const list = [[added, 'new'], [changed, 'changed'], [removed, 'gone']].filter(([l]) => l.length);
  return list.length ? list.map(([l, what]) => `${many(l.length, 'part')} ${what}${l.length <= 3 ? ` (${l.join(', ')})` : ''}`).join(', ') : 'nothing has changed';
}

async function run(text, work, done) {
  if (busy) return;
  busy = text;
  said = '';
  draw();
  try {
    const result = await work();
    if (result !== undefined) said = done(result);
  } catch (err) {
    fail(err instanceof Error ? err : new Error(err?.message || String(err)));
  } finally {
    busy = '';
    stopper = null;
    draw();
    redrawAll();
  }
}

/** For reading a web service: shows how far it is, and a button to stop. */
function watch() {
  stopper = new AbortController();
  const text = busy;
  draw();
  return {
    signal: stopper.signal,
    progress(done, all) {
      busy = `${text} ${number(done)} of ${number(all)} requests`;
      const line = dialog?.querySelector('[role=status]');
      if (line) line.textContent = busy;
    },
  };
}
const watched = (where) => (where.kind === 'web' ? watch() : undefined);

/** Do what may be refused without a token; then the dialog asks for one, and `work` is done again with it. */
async function signedIn(where, work) {
  try {
    const result = await work();
    waiting = null;
    return result;
  } catch (err) {
    if (!model.wantsToken(err) || !KINDS[where.kind].token) throw err;
    // From the menu or the list the window is not open yet, and opening it begins anew.
    if (!dialog?.open) openDialog('team-library');
    waiting = { where, work, why: err.message };
    return undefined;
  }
}

const use = (kind) => run('Reading the library…', async () => {
  const where = await model.locate(kind, KINDS[kind].address && (typed[kind] || '').trim());
  return where ? signedIn(where, () => model.use(where, watched(where))) : undefined;
}, ({ changes }) => (changes ? `Read again: ${changesInWords(changes)}.` : ''));

const refreshed = ({ changes }) => {
  const text = `The library is up to date: ${changesInWords(changes)}.`;
  if (!dialog?.open) toast(text);
  return text;
};
/** Get it anew; also from the panel and the menu. */
export const refreshNow = () => run('Refreshing…', () => signedIn(model.inUse(), () => model.refresh(watched(model.inUse()))), refreshed);

const sendToken = (token) => {
  const { where, work } = waiting;
  return run('Reading the library…', async () => { await model.setToken(where, token); return signedIn(where, work); }, (result) => (result.changes ? refreshed(result) : ''));
};
export const isBusy = () => !!busy;

async function stop() {
  const { name } = model.inUse();
  if (!await confirm(`Stop using the library ${name}? The copy on this computer is deleted; the library itself stays as it is. Designs keep their parts.`)) return;
  await run('Removing the copy…', () => model.forget().then(() => null), () => '');
}

async function template() {
  const text = call('team.template', { project: state.project, config: state.config });
  if (await saveTextFile('parts.csv', text, { description: 'Table', ext: ['csv'] })) toast('Saved parts.csv. Give every part a number in the first column.');
}

// ---- what it says ------------------------------------------------------------------------------------------

function inUse(a) {
  const approved = model.approvedParts().length, all = model.allParts().length;
  const own = [a.symbols && many(a.symbols, 'symbol library').replace('librarys', 'libraries'), a.footprints && many(a.footprints, 'footprint')].filter(Boolean);
  return [
    h('p', {}, h('strong', {}, a.name), ` is in use, ${KINDS[a.kind].from}.`),
    h('p', { class: 'teamlib-path' }, a.place),
    h('p', {}, `${many(approved, 'approved part')}${all > approved ? `, and ${number(all - approved)} that may not be used` : ''}${own.length ? `, with ${own.join(' and ')} of its own` : ''}. Approved parts come first when you search for a component.`),
    h('p', { class: 'muted' }, `Last read ${when(a.date)}. This copy is on your computer and is used when the library cannot be reached.`),
    model.problem() ? h('p', { class: 'warn' }, `The last refresh did not work: ${model.problem()}`) : null,
    a.notes.length ? h('details', { class: 'teamlib-notes' }, h('summary', {}, `${many(a.notes.length, 'remark')} about what is in it`), h('ul', {}, a.notes.map((n) => h('li', {}, n)))) : null,
  ];
}

/** The field for a token, where the library wants one. */
function tokenField() {
  const { where, why } = waiting;
  const field = h('input', { type: 'password', autocomplete: 'off', 'aria-label': 'Token', placeholder: 'Token', onkeydown: (e) => { e.stopPropagation(); if (e.key === 'Enter') void sendToken(field.value); } });
  return [
    h('p', {}, h('strong', {}, why)), h('p', { class: 'teamlib-path' }, where.place),
    h('p', { class: 'muted' }, `${KINDS[where.kind].token} It is kept ${isDesktop ? 'in the key store of your system' : 'in the memory of this page until you close it'} and goes only to this address.`),
    h('div', { class: 'teamlib-address' }, field, h('button', { class: 'primary', disabled: !!busy, onclick: () => void sendToken(field.value) }, 'Use this token'),
      h('button', { class: 'outline', disabled: !!busy, onclick: () => { waiting = null; draw(); } }, 'Not now')),
  ];
}

function offer() {
  return [
    h('p', {}, 'The parts your company or team has approved, with your own part numbers and fields. They come first in the search, and Electura marks parts in a design that are not in the library or are no longer as it has them.'),
    ...kinds().map(([kind, k]) => h('div', { class: 'teamlib-kind' },
      h('div', {}, h('strong', {}, k.title), h('p', { class: 'muted' }, k.about),
        k.address ? h('input', { type: 'text', value: typed[kind] || '', placeholder: k.address, 'aria-label': `Address of ${k.title.toLowerCase()}`, spellcheck: false, oninput: (e) => { typed[kind] = e.target.value; }, onkeydown: (e) => { e.stopPropagation(); if (e.key === 'Enter') void use(kind); } }) : null),
      h('button', { class: 'outline', disabled: !!busy, onclick: () => (k.address && !(typed[kind] || '').trim() ? toast('Type its address first.') : use(kind)) }, k.button))),
    isDesktop ? null : h('p', { class: 'muted' }, 'A browser forgets the folder when the page is closed: choose it again for a refresh. The desktop app remembers it, and can use a git repository or a database file. In a browser, put an SQLite file in the folder; a web service has to take requests from web pages.'),
    h('p', { class: 'muted' }, 'No library yet? Save the parts of the design that is open as a table, give them numbers, and put it in a folder. ',
      h('button', { class: 'outline small', onclick: () => void template().catch(fail) }, 'Save parts.csv…')),
  ];
}

export function draw() {
  if (!dialog) return;
  const a = model.inUse();
  const button = (text, action, kind = 'outline') => h('button', { class: kind, disabled: !!busy, onclick: action }, text);
  dialog.replaceChildren(
    h('div', { class: 'dialog-head' }, h('strong', {}, 'Library of a company or team'), h('span', { class: 'spacer' }), helpButton('dialog/team-library')),
    h('div', { class: 'teamlib-body' }, waiting ? tokenField() : a ? inUse(a) : offer(), busy || said ? h('p', { role: 'status', class: busy ? 'muted' : 'teamlib-said' }, busy || said) : null),
    h('div', { class: 'dialog-foot' },
      a ? button('Stop using it…', () => void stop()) : null, h('span', { class: 'spacer' }),
      stopper ? h('button', { class: 'outline', onclick: () => stopper?.abort() }, 'Stop') : null,
      h('button', { onclick: () => dialog.close() }, 'Close'),
      a && !waiting ? button(isDesktop || a.kind === 'web' ? 'Refresh' : 'Choose the folder again…', refreshNow, 'primary') : null),
  );
}

export function open(el) {
  dialog = el;
  said = '';
  waiting = null;
  draw();
}
