// Help inside the app, without internet: the pages of docs/help, with a search. It stands beside the
// drawing, so that one can read and work at the same time; over an open dialog it is a dialog itself.
// What leads where is in the pages: see help() and helpButton() in shell.js.

import { register, style, openDialog, onHelp, activeTool, rightPanelNow } from '../../shell.js';
import { state } from '../../store.js';
import { h, toast } from '../../ui.js';
import { createView } from './view.js';

style(new URL('./help.css', import.meta.url));

const beside = h('aside', { id: 'help-beside', 'aria-label': 'Help', hidden: true });
let dialog = null;
let loading = null;
let view = null;

/** The pages come with the app, in ui/core/help.json. They are read when they are first wanted. */
function load() {
  return loading ||= (async () => {
    const res = await fetch(new URL('../../../core/help.json', import.meta.url));
    if (!res.ok) throw new Error('The help pages are missing from this copy of Electura (core/help.json).');
    view = createView(await res.json(), { onClose: close });
    return view;
  })().catch((err) => { loading = null; throw err; });
}

const otherDialog = () => [...document.querySelectorAll('dialog[open]')].filter((d) => d !== dialog).at(-1);
const isBeside = () => !beside.hidden;

function close() {
  if (dialog.open) return dialog.close();
  beside.hidden = true;
  document.body.classList.remove('help-open');
}

/** Put the help on screen, where it can be reached now. */
async function show(what) {
  const v = await load();
  if (dialog.open || otherDialog()) {
    dialog.replaceChildren(v.el);
    if (!dialog.open) openDialog('help');
  } else {
    beside.replaceChildren(v.el);
    beside.hidden = false;
    document.body.classList.add('help-open');
  }
  what(v);
}

/** What the user is doing now: the dialog that is open, the tool in hand, the panel on the right, or the editor. */
export function topicNow() {
  const open = otherDialog();
  if (open) return open.dataset.help || `dialog/${open.id}`;
  const tool = activeTool();
  if (tool && tool.id !== 'select') return `tool/${state.mode}/${tool.id}`;
  const panel = rightPanelNow();
  if (panel && !/inspector/.test(panel.id)) return `panel/${panel.id}`;
  return `tool/${state.mode}/select`;
}

const about = (topic) => show((v) => { if (!v.about(topic)) console.warn(`No help page names "${topic}".`); });
const page = (name) => () => show((v) => v.go(name));
/** The same key that opens it closes it, unless it has something else to say. */
async function toggle() {
  const topic = topicNow();
  const there = view?.topics.get(topic), now = view?.shown();
  if ((isBeside() || dialog.open) && there && now?.page === there.page && now.section === there.section) return close();
  return about(topic);
}

onHelp((topic) => about(topic).catch((err) => { console.error(err); toast(err.message, 'error'); }));

const entry = (group, label, action, key) => ({ menu: 'help', group, label, action, key });
register({
  id: 'help',
  menu: [
    entry('pages', 'Help for what you are doing', toggle, '?'),
    entry('pages', 'First steps', page('first-steps')),
    entry('pages', 'All pages', page('README')),
    entry('pages', 'Keys', page('keys')),
    entry('pages', 'Search the help…', () => show((v) => v.search())),
    entry('about', 'About Electura', page('about')),
  ],
  dialogs: [{
    id: 'help', className: 'sheet-dialog help-dialog',
    mount: (el) => {
      dialog = el;
      el.addEventListener('click', (e) => { if (e.target === el) el.close(); });
      // Back beside the drawing, if it was there. The browser says so late: it may be open again by now.
      el.addEventListener('close', () => { if (!el.open && isBeside() && view) beside.replaceChildren(view.el); });
    },
  }],
});

document.getElementById('app')?.append(beside);
// The shell leaves keys alone while a dialog is open, and the editors of the library keep theirs to themselves.
window.addEventListener('keydown', (e) => {
  const field = document.activeElement?.closest?.('input, textarea, [contenteditable]');
  const typing = field && !/^(radio|checkbox|button|range)$/.test(field.type);
  if (e.key === '?' && !typing && (otherDialog() || dialog.open)) {
    e.preventDefault();
    e.stopImmediatePropagation();
    toggle().catch((err) => toast(err.message, 'error'));
  } else if (e.key === 'Escape' && isBeside() && !dialog.open && beside.contains(document.activeElement)) {
    e.stopImmediatePropagation();
    close();
  }
}, { capture: true });
