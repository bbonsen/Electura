// The dialog of the library: take one into use, see what is in use, refresh it, and stop.

import { refresh as redrawAll, helpButton } from '../../shell.js';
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
};

let dialog = null, busy = '', said = '';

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
    fail(err);
  } finally {
    busy = '';
    draw();
    redrawAll();
  }
}

const use = (kind) => run('Reading the library…', () => model.choose(kind), ({ changes }) => (changes ? `Read again: ${changesInWords(changes)}.` : ''));

/** Get it anew; also from the panel and the menu. */
export const refreshNow = () => run('Refreshing…', () => model.refresh(), ({ changes }) => {
  const text = `The library is up to date: ${changesInWords(changes)}.`;
  if (!dialog?.open) toast(text);
  return text;
});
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

function offer() {
  return [
    h('p', {}, 'The parts your company or team has approved, with your own part numbers and fields. They come first in the search, and Electura marks parts in a design that are not in the library or are no longer as it has them.'),
    ...Object.entries(KINDS).map(([kind, k]) => h('div', { class: 'teamlib-kind' },
      h('div', {}, h('strong', {}, k.title), h('p', { class: 'muted' }, k.about)),
      h('button', { class: 'outline', disabled: !!busy, onclick: () => use(kind) }, k.button))),
    isDesktop ? null : h('p', { class: 'muted' }, 'A browser forgets the folder when the page is closed: choose it again for a refresh. The desktop app remembers it.'),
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
    h('div', { class: 'teamlib-body' }, a ? inUse(a) : offer(), busy || said ? h('p', { role: 'status', class: busy ? 'muted' : 'teamlib-said' }, busy || said) : null),
    h('div', { class: 'dialog-foot' },
      a ? button('Stop using it…', () => void stop()) : null, h('span', { class: 'spacer' }),
      h('button', { onclick: () => dialog.close() }, 'Close'),
      a ? button(isDesktop ? 'Refresh' : 'Choose the folder again…', refreshNow, 'primary') : null),
  );
}

export function open(el) {
  dialog = el;
  said = '';
  draw();
}
