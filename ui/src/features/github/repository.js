// The repository of a project: versions of it, branches, and exchanging them with GitHub or another
// host. Only the Push button sends anything. Whatever replaces the project is in a version by then or
// can be undone.

import { register, openDialog, helpButton } from '../../shell.js';
import { state, emit, tabs, currentTab, showTab, openProject, setProject, replaceWhole, wholeProject, serialize, mutate, undo } from '../../store.js';
import { call } from '../../core.js';
import { confirm } from '../../platform.js';
import { fitView } from '../../editor.js';
import { h, icon, toast, showMenu } from '../../ui.js';
import { readProject, showComparison, showMerge } from './compare.js';
import { available, repo } from './backend.js';

const PAGE = 30;
const plural = (n, one, many = one + 's') => `${n} ${n === 1 ? one : many}`;

let ui = null;
/** What the dialog knows. `ask` is the form that is open: 'address', 'sign-in', 'copy', 'branch'. */
let now = null;
/** What was typed and not used yet, kept when the dialog draws itself again. Never a token. */
let typed = {};

/** The file of the project the dialog was opened for. */
const path = () => now?.tab.file?.path || null;

// ---- doing things ---------------------------------------------------------------------------------------

/**
 * Do one thing at a time, say what, and put a failure where the user is looking. With `away` it may
 * take long and touches nothing in the window: the user can close the dialog meanwhile.
 */
async function doing(what, fn, { away = false } = {}) {
  if (!now || now.busy) return;
  Object.assign(now, { busy: what, away, problem: null });
  draw();
  try {
    await fn();
  } catch (err) {
    if (!err.kind) console.error(err);
    now.problem = { message: err.message, kind: err.kind };
    if (err.kind === 'sign-in' && now.status?.remote?.origin) now.ask = 'sign-in';
    if (err.kind === 'no-remote') now.ask = 'address';
  }
  now.busy = null;
  if (ui.dialog.open) draw();
  else {
    if (now.problem) toast(now.problem.message, 'error');
    forget();
  }
}
function forget() { now = null; typed = {}; }

async function load() {
  const file = path();
  now.found = file ? await repo('find', { path: file }) : null;
  now.status = null;
  now.versions = [];
  now.changes = null;
  if (!now.found?.linked || !now.found.git) return;
  await look();
}

/** How things are now, after anything that may have changed them. */
async function look() {
  // Something that took long has ended, and the user is in another project: there is nothing to show.
  if (now.tab !== currentTab()) return;
  const text = now.text = serialize();
  now.status = await repo('status', { path: path(), text });
  now.signedIn = now.status.remote?.origin ? await repo('signed_in', { url: now.status.remote.url }) : false;
  now.versions = await repo('history', { path: path(), count: PAGE + 1, skip: 0 });
  now.more = now.versions.length > PAGE;
  now.versions.length = Math.min(now.versions.length, PAGE);
  const { head, changed } = now.status;
  now.changes = null;
  now.before = head ? await repo('read', { path: path(), id: head }) : null;
  if (changed && now.before) now.changes = call('diff.projects', { project: wholeProject(), before: readProject(now.before) });
}

/** The project in the window is what is in the file: nothing is left to save. */
function saved() {
  state.dirty = false;
  emit('change');
}

const configurationIn = (p) => (p.configurations?.some((c) => c.id === state.config) ? state.config : null);

/** Put a project from the repository in the place of this one, as one undo step. */
function take(p) {
  replaceWhole(p, configurationIn(p));
}

const suggestion = () => (now.before === null ? 'First version' : now.changes?.summary || 'Save the project');

async function commit(replace = false) {
  const message = (typed.message ?? suggestion()).trim();
  if (!message) throw new Error('Say in a few words what changed.');
  try {
    await repo('commit', { path: path(), text: serialize(), message, replace });
  } catch (err) {
    if (err.kind !== 'found') throw err;
    return await changedOutside(err);
  }
  typed.message = undefined;
  saved();
  await look();
  toast('The version is made. It is on this computer until you push it.');
}

/** The file holds something this window does not know: show it, and let the user say which one it is. */
async function changedOutside(err) {
  const disk = readProject(await repo('disk', { path: path() }), 'The file on disk');
  const mine = wholeProject();
  showComparison({
    before: disk, after: mine, title: 'The project file was changed outside this window', from: 'The file', to: 'This window',
    actions: [
      { label: 'Use the file', run: () => { take(disk); toast('The project is as in the file now. Undo brings back yours.'); again(); return true; } },
      { label: 'Commit this window', primary: true, run: async () => {
        if (!await confirm('Make a version of the project as it is in this window, in the place of what is in the file? Undo brings back the file.')) return false;
        take(disk);
        take(mine);
        again(() => commit(true));
        return true;
      } },
    ],
  });
  throw err;
}

/** Do something more, or only look again, once what is running has ended. */
const again = (fn = look) => setTimeout(() => doing('Looking…', fn));

async function needsCommit() {
  // A program that works on the design may have changed it since.
  if (serialize() !== now.text) await look();
  if (now.status.changed) throw Object.assign(new Error('Commit your changes first. Then nothing of them can get lost.'), { kind: 'dirty' });
}

async function fetchNew() {
  await repo('fetch', { path: path() });
  await look();
  if (!now.status.behind) toast('There is nothing new.');
}

/** Take over what a branch has and this one does not; without a name, the same branch in the other repository. */
async function bring(branch = null) {
  await needsCommit();
  const from = branch || 'the repository';
  const i = await repo('incoming', { path: path(), branch });
  if (i.kind === 'none') { toast(`Nothing in ${from} is new to you.`); return; }
  const mine = serialize();
  const theirs = i.theirs && readProject(i.theirs, `The project in ${from}`);
  if (i.kind === 'forward') {
    const forward = async () => {
      const text = await repo('forward', { path: path(), text: mine, id: i.id });
      take(readProject(text));
      saved();
      toast('You have the latest version. Undo brings back the project as it was.');
      again();
      return true;
    };
    const same = theirs && !call('diff.projects', { project: theirs, before: wholeProject() }).changes.length;
    if (!theirs || same) { await forward(); return; }
    showComparison({ before: wholeProject(), after: theirs, title: `New in ${from}`, from: 'Yours', to: 'New', actions: [{ label: 'Take over', primary: true, run: forward }] });
    return;
  }
  const done = async (result) => {
    // First in the window, for what goes into the version is the project as this window saves it.
    if (theirs) take(result);
    const text = serialize();
    try {
      await repo('merge', { path: path(), mine, id: i.id, head: i.head, text, message: branch ? `Merge ${branch}` : `Merge the versions of ${now.status.branch || 'the repository'}` });
    } catch (err) {
      if (theirs) undo();
      throw err;
    }
    saved();
    toast(theirs ? 'Merged, and kept as a version. Undo brings back the project as it was.' : 'Merged.');
    again();
  };
  // The other side never had this project, or removed it: there is nothing to choose.
  if (!theirs) {
    const why = i.base ? `The project is not in ${from} any more. Merge the rest and keep your project?` : `${from[0].toUpperCase() + from.slice(1)} does not have this project yet. Merge what is there with yours?`;
    if (await confirm(why)) await done(JSON.parse(mine));
    return;
  }
  showMerge({ theirs, base: i.base && readProject(i.base, 'The common version'), title: `Merge ${from} into yours`, from, done });
}

async function push() {
  await repo('push', { path: path() });
  await look();
  toast('Pushed.');
}

async function switchTo(name) {
  await needsCommit();
  const text = await repo('switch', { path: path(), text: serialize(), name });
  setProject(readProject(text), state.file);
  fitView();
  await look();
  toast(`You are on the branch ${name}.`);
}

async function newBranch(name) {
  await repo('new_branch', { path: path(), name });
  Object.assign(typed, { branch: '' });
  now.ask = null;
  await look();
}

async function compareWith(v) {
  const text = await repo('read', { path: path(), id: v.id });
  if (!text) throw new Error('The project was not in this version.');
  const old = readProject(text, 'This version');
  const name = when(v.date);
  showComparison({
    before: old, after: wholeProject(), title: `Since “${title(v)}”`, from: name, to: 'Now',
    actions: [{ label: 'Go back to this version', run: () => {
      take(old);
      toast('The project is as it was then. Undo brings back what you had; commit to keep it.');
      again();
      return true;
    } }],
  });
}

/** What one version changed. */
async function compareWithin(v) {
  const [text, before] = await Promise.all([repo('read', { path: path(), id: v.id }), v.parent && repo('read', { path: path(), id: v.parent })]);
  if (!text || !before) throw new Error('This is the first version of the project: there is nothing to compare it with.');
  showComparison({ before: readProject(before), after: readProject(text), title: title(v), from: 'Before', to: 'After' });
}

async function link() {
  if (!await repo('link', { path: path() })) return;
  await load();
  remember();
}

/** Note in the project which repository it belongs to; the page of it, never a folder of this computer. */
function remember() {
  const web = now.status?.remote?.web;
  if (web && state.project.meta?.repository !== web) mutate((p) => { p.meta = { ...p.meta, repository: web }; });
}

async function setAddress(url) {
  await repo('set_remote', { path: path(), url });
  now.ask = null;
  await look();
  remember();
  await look();
}

async function signIn(field) {
  const token = field.value;
  field.value = '';
  await repo('sign_in', { url: now.status?.remote?.url || typed.copy, token });
  now.ask = now.ask === 'sign-in' ? null : now.ask;
  now.needsToken = false;
  if (now.status) await look();
  toast('Your sign-in is kept in the key store of this computer.');
}

async function copy(url) {
  try {
    const done = await repo('copy', { url });
    if (!done) return;
    Object.assign(now, { copied: done, needsToken: false });
    if (done.projects.length === 1) await openCopied(done.projects[0]);
  } catch (err) {
    now.needsToken = err.kind === 'sign-in' || err.kind === 'not-found';
    throw err;
  }
}

async function openCopied(project) {
  const f = await repo('open', { folder: now.copied.folder, project });
  const there = tabs().find((t) => t.file?.path === f.path);
  if (there) showTab(there);
  else {
    openProject(readProject(f.text, f.name), { file: { name: f.name, path: f.path } });
    fitView();
  }
  Object.assign(now, { tab: currentTab(), ask: null, copied: null });
  await load();
}

// ---- drawing --------------------------------------------------------------------------------------------------

const title = (v) => v.message.split('\n')[0] || 'Without a message';
const when = (date) => new Date(date).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
const button = (label, what, fn, { away, ...attrs } = {}) => h('button', { class: 'outline', ...attrs, disabled: !!now.busy || !!attrs.disabled, onclick: () => doing(what, fn, { away }) }, label);
const opener = (label, ask, attrs = {}) => h('button', { class: 'outline', ...attrs, disabled: !!now.busy, 'aria-expanded': String(now.ask === ask), onclick: () => { now.ask = now.ask === ask ? null : ask; draw(); focusForm(); } }, label);
const note = (...text) => h('p', { class: 'repo-note muted' }, ...text);
const focusForm = () => ui.body.querySelector('form input')?.focus();

/** A form of one or more fields; Enter does what its button does. */
function form(label, fields, what, run, cancel = true) {
  return h('form', { class: 'repo-form', onsubmit: (e) => { e.preventDefault(); doing(what, run); } },
    fields, h('div', { class: 'repo-buttons' },
      cancel && h('button', { type: 'button', onclick: () => { now.ask = null; now.problem = null; draw(); } }, 'Cancel'),
      h('button', { class: 'primary', type: 'submit', disabled: !!now.busy }, label)));
}
function field(label, key, attrs = {}) {
  const input = h('input', { type: 'text', id: 'repo-' + key, value: typed[key] || '', spellcheck: 'false', autocomplete: 'off', oninput: () => { typed[key] = input.value; }, ...attrs });
  return h('div', { class: 'field' }, h('label', { for: 'repo-' + key }, label), input);
}

function tokenForm(url) {
  const input = h('input', { type: 'password', id: 'repo-token', autocomplete: 'off', 'aria-describedby': 'repo-token-help' });
  const github = /^https:\/\/github\.com\//.test(url);
  return form('Sign in', [
    h('div', { class: 'field' }, h('label', { for: 'repo-token' }, 'Access token'), input),
    h('p', { class: 'repo-note muted', id: 'repo-token-help' }, github
      ? 'Make one on GitHub under Settings, Developer settings, Personal access tokens, Fine-grained tokens. Choose only this repository, with the permission Contents: Read and write.'
      : 'Make one in the settings of your account there, with permission to read and write this repository.',
    ' It is kept in the key store of this computer and sent to this host only.'),
  ], 'Keeping the sign-in…', () => signIn(input));
}

const copyForm = () => [
  form('Copy to this computer', [field('Address', 'copy', { placeholder: 'https://github.com/owner/name' }), note('Choose a folder next; the repository is copied into it.')], 'Copying the repository…', () => copy(typed.copy || '')),
  now.needsToken && /^https?:/.test(typed.copy || '') ? h('section', {}, note('For a private repository, sign in first.'), tokenForm(typed.copy)) : null,
  now.copied ? h('section', {}, h('h3', {}, 'Projects in it'),
    now.copied.projects.length ? h('div', { class: 'repo-list' }, now.copied.projects.map((p) => button(p, 'Opening…', () => openCopied(p))))
      : note(`There is no Electura project in it yet. Save your project into the folder ${now.copied.folder}, and open this window again.`)) : null,
];

function changesSection() {
  const { status, changes, before } = now;
  if (!status.changed) return h('section', {}, h('h3', {}, 'Changes'), note('Everything is in a version.'));
  const list = changes?.changes || [];
  const message = h('textarea', { rows: 2, id: 'repo-message', 'aria-label': 'What changed', oninput: () => { typed.message = message.value; } });
  message.value = typed.message ?? suggestion();
  return h('section', {},
    h('h3', {}, 'Changes since the last version', h('span', { class: 'spacer' }),
      before && list.length ? button('Show them', 'Comparing…', async () => { showComparison({ before: readProject(before), after: wholeProject(), title: 'Not in a version yet', from: 'Last version', to: 'Now' }); }, { class: 'small' }) : null),
    before === null ? note('The project is not in a version yet.')
      : list.length ? h('ul', { class: 'repo-changes' }, list.slice(0, 6).map((c) => h('li', {}, c.text)), list.length > 6 ? h('li', { class: 'muted' }, `and ${list.length - 6} more`) : null)
        : note('Only the way the file is written differs.'),
    message,
    !status.author ? form('Keep', [
      note('Every version says who made it. Everyone who can see the repository sees this; GitHub has an address without your own in it for you, under Settings, Emails.'),
      field('Name', 'name'), field('E-mail', 'email')], 'Keeping your name…', async () => {
      await repo('author', { path: path(), name: typed.name || '', email: typed.email || '' });
      await look();
    }, false) : h('div', { class: 'repo-buttons' }, h('span', { class: 'muted' }, `as ${status.author.name}`), button('Commit', 'Making the version…', () => commit(), { class: 'primary' })));
}

function exchangeSection() {
  const { status: s } = now;
  if (!s.remote || now.ask === 'address') {
    typed.address ??= s.remote?.url || state.project.meta?.repository || '';
    return h('section', {}, h('h3', {}, 'On GitHub'),
      now.ask === 'address' ? form('Keep', [field('Address', 'address', { placeholder: 'https://github.com/owner/name' }), note('Make an empty repository on GitHub first, and give the address of its page.')], 'Keeping the address…', () => setAddress(typed.address || ''))
        : [note('The versions are on this computer only.'), h('div', { class: 'repo-buttons' }, opener('Connect to GitHub…', 'address'))]);
  }
  const waiting = [s.ahead ? `${plural(s.ahead, 'version')} to push` : '', s.behind ? `${plural(s.behind, 'version')} to get` : ''].filter(Boolean).join(', ');
  const toPush = s.head && (s.ahead || !s.published);
  return h('section', {},
    h('h3', {}, 'With the repository', h('span', { class: 'spacer' }), h('button', { class: 'icon small', title: 'More', 'aria-label': 'More about the repository', disabled: !!now.busy, onclick: (e) => showMenu(e.currentTarget, [
      { label: 'Change the address…', action: () => { typed.address = s.remote.url; now.ask = 'address'; draw(); focusForm(); } },
      ...(s.remote.origin ? [{ label: now.signedIn ? 'Sign in with another token…' : 'Sign in…', action: () => { now.ask = 'sign-in'; draw(); focusForm(); } }] : []),
      ...(now.signedIn ? [{ label: 'Sign out', action: () => doing('Signing out…', async () => { await repo('sign_out', { url: s.remote.url }); await look(); }) }] : []),
    ]) }, icon('M5 12h.01 M12 12h.01 M19 12h.01'))),
    note(h('span', { class: 'repo-address' }, s.remote.web || s.remote.url), h('br'),
      waiting || (s.published ? 'Nothing to push, and nothing new when Electura last looked.' : 'This branch is not there yet.')),
    now.ask === 'sign-in' && s.remote.origin ? tokenForm(s.remote.url) : null,
    h('div', { class: 'repo-buttons' },
      button('Look for new versions', 'Looking for new versions…', fetchNew, { away: true }),
      s.behind ? button(`Get ${plural(s.behind, 'version')}`, 'Comparing…', () => bring(), { class: s.changed ? 'outline' : 'primary' }) : null,
      button(s.ahead ? `Push ${plural(s.ahead, 'version')}` : 'Push', 'Pushing…', push, { away: true, class: toPush && !s.behind ? 'primary' : 'outline', disabled: !toPush })));
}

function branchBar() {
  const s = now.status;
  const others = s.branches.filter((b) => !b.current);
  const select = h('select', { id: 'repo-branch', disabled: !!now.busy, 'aria-label': 'Branch', onchange: () => { const to = select.value; select.value = s.branch || ''; doing('Changing the branch…', () => switchTo(to)); } },
    s.branch ? null : h('option', { value: '' }, 'No branch'),
    s.branches.map((b) => h('option', { value: b.name, selected: b.current }, b.name + (b.remote ? ' (not on this computer yet)' : ''))));
  return h('div', { class: 'repo-branch' }, h('span', { class: 'muted' }, 'Branch'), select,
    h('button', { class: 'outline', disabled: !!now.busy || !others.length, onclick: (e) => showMenu(e.currentTarget, [{ heading: `Merge into ${s.branch || 'this version'}` }, ...others.map((b) => ({ label: b.name, action: () => doing('Comparing…', () => bring(b.name)) }))]) }, 'Merge…'),
    s.head ? opener('New branch…', 'branch') : null);
}

function historySection() {
  const row = (v) => h('li', {},
    h('div', { class: 'repo-version' },
      h('span', { class: 'repo-title', title: v.message }, title(v)),
      h('span', { class: 'muted' }, `${v.author}, ${when(v.date)}`, now.status.remote && v.local ? h('span', { class: 'repo-local' }, 'not pushed') : null)),
    v.parent ? button('What changed', 'Comparing…', () => compareWithin(v), { class: 'small' }) : null,
    button('Compare with now', 'Comparing…', () => compareWith(v), { class: 'small' }));
  return h('section', {}, h('h3', {}, 'Versions'),
    now.versions.length ? h('ol', { class: 'repo-versions' }, now.versions.map(row)) : note('None yet.'),
    now.more ? button('Show older ones', 'Reading the history…', async () => {
      const next = await repo('history', { path: path(), count: PAGE + 1, skip: now.versions.length });
      now.more = next.length > PAGE;
      now.versions.push(...next.slice(0, PAGE));
    }) : null);
}

function content() {
  if (now.ask === 'copy') return copyForm();
  if (!now.found) {
    if (path()) return now.problem ? [] : [note('Looking…')];
    return [note('With a repository you keep versions of your project, go back to any of them, and work on it with others through GitHub.'),
      note('Save this project to a file first (File, Save), or begin with a repository that is there already.'),
      h('div', { class: 'repo-buttons' }, opener('Copy a repository from GitHub…', 'copy'))];
  }
  const { found, status } = now;
  if (!found.git) return [note('Electura uses the program git for this, and it is not on this computer. Install it from git-scm.com (on a Mac: xcode-select --install in the Terminal), and open this window again.')];
  if (!found.linked) {
    return [
      note(found.root ? 'This project is in a folder with a git repository:' : 'This project is not in a repository yet. One can begin in its folder:'), h('p', { class: 'repo-address' }, found.root || found.folder),
      h('div', { class: 'repo-buttons' }, opener('Copy a repository from GitHub…', 'copy'), button(found.root ? 'Link to this repository…' : 'Begin a repository here…', 'Linking…', link, { class: 'primary' }))];
  }
  if (!status) return now.problem ? [] : [note('Looking…')];
  return [
    status.merging ? h('p', { class: 'repo-problem' }, 'Another program began a merge in this repository. Finish it there first.') : null,
    branchBar(),
    now.ask === 'branch' ? form('Make the branch', [field('Name', 'branch', { placeholder: 'usb-c' }), note('It begins at the last version; changes that are not in a version come along.')], 'Making the branch…', () => newBranch((typed.branch || '').trim())) : null,
    changesSection(), exchangeSection(), historySection(),
  ];
}

function draw() {
  if (!now) return;
  const focus = document.activeElement?.id, top = ui.body.scrollTop;
  ui.problem.hidden = !now.problem;
  ui.problem.textContent = now.problem?.message || '';
  ui.body.replaceChildren(...content().flat(2).filter(Boolean));
  ui.body.scrollTop = top;
  ui.body.setAttribute('aria-busy', String(!!now.busy));
  ui.foot.replaceChildren(...[helpButton('dialog/repository'), h('span', { class: 'muted', role: 'status' }, now.busy || ''), h('span', { class: 'spacer' }),
    now.status ? h('button', { disabled: !!now.busy, onclick: () => doing('Unlinking…', async () => {
      if (!await confirm('Forget the link? The repository and its versions stay as they are.')) return;
      await repo('unlink', { path: path() });
      await load();
    }) }, 'Unlink') : null,
    h('button', { disabled: !!now.busy && !now.away, onclick: () => ui.dialog.close() }, 'Close')].filter(Boolean));
  if (focus?.startsWith('repo-')) document.getElementById(focus)?.focus();
}

export function showRepository(ask = null) {
  if (now?.busy && now.tab !== currentTab()) return toast(`${now.busy} That is for “${now.tab.project.name}”; try again when it is done.`);
  if (now?.busy) { openDialog('repository'); draw(); return; }
  now = { tab: currentTab(), busy: null, problem: null, ask, versions: [], found: null, status: null };
  openDialog('repository');
  if (path()) return doing('Looking…', load);
  draw();
}

function mount(dialog) {
  ui = { dialog, problem: h('p', { class: 'repo-problem', role: 'alert' }), body: h('div', { class: 'repo-body' }), foot: h('div', { class: 'dialog-foot' }) };
  dialog.append(h('div', { class: 'dialog-head' }, h('strong', {}, 'Versions and GitHub')), ui.problem, ui.body, ui.foot);
  dialog.addEventListener('cancel', (e) => { if (now?.busy && !now.away) e.preventDefault(); });
  // The event may come late, when the dialog is open again.
  dialog.addEventListener('close', () => { if (!dialog.open && !now?.busy) forget(); });
}

/** For tests: what the dialog knows. */
export const known = () => now;

if (available) {
  register({
    id: 'repository',
    dialogs: [{ id: 'repository', className: 'sheet-dialog repo-dialog', mount }],
    menu: [{ menu: 'file', group: 'project', order: 1, label: 'Versions and GitHub…', action: () => showRepository() }],
  });
}
