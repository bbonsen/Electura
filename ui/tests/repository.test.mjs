// The repository of a project in the window, with a stand-in for the desktop app that keeps versions in
// memory. What git itself does is tested in `electura-app/src/git/tests.rs`.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

installPage();
globalThis.requestAnimationFrame = (fn) => setTimeout(fn, 1);
globalThis.cancelAnimationFrame = (id) => clearTimeout(id);
globalThis.getComputedStyle = () => ({ getPropertyValue: () => '#888' });

// ---- the stand-in ----------------------------------------------------------------------------------------
const calls = [];
const questions = [];
let yes = true;
let git;
const fail = (kind, message = kind) => { throw { kind, message }; };
const ids = (list) => list.map((v) => v.id);
const answers = {
  confirm: ({ message }) => { questions.push(message); return yes; },
  repo_find: () => ({ git: true, root: '/work', folder: '/work', linked: git.linked }),
  repo_link: () => (git.linked = yes),
  repo_unlink: () => { git.linked = false; },
  repo_signed_in: () => !!git.token,
  repo_sign_in: ({ token }) => { git.token = token; },
  repo_status: ({ text }) => {
    const here = git.branches[git.branch], head = here.at(-1);
    return {
      branch: git.branch, branches: Object.keys(git.branches).map((name) => ({ name, current: name === git.branch, remote: false })), head: head?.id || null,
      changed: head?.text !== text, others: 0, ahead: here.filter((v) => !ids(git.there).includes(v.id)).length, behind: git.fetched.filter((v) => !ids(here).includes(v.id)).length,
      published: git.there.length > 0, remote: git.remote && { url: git.remote, web: git.remote, origin: new URL(git.remote).origin }, author: git.author, merging: false,
    };
  },
  repo_history: ({ count, skip: from }) => git.branches[git.branch].toReversed().slice(from, from + count).map((v) => ({ ...v, text: undefined, author: 'Ann', date: '2026-01-02T03:04:05Z', local: true })),
  repo_read: ({ id }) => [...Object.values(git.branches).flat(), ...git.there].find((v) => v.id === id).text,
  repo_disk: () => git.disk,
  repo_author: (a) => { git.author = a; },
  repo_commit: ({ text, message, replace }) => {
    if (git.touched && !replace) fail('found');
    git.touched = false;
    return version(text, message);
  },
  repo_set_remote: ({ url }) => { git.remote = url; },
  repo_fetch: () => { git.fetched = [...git.there]; },
  repo_push: () => { if (!git.token) fail('sign-in', 'Pushing needs a sign-in.'); git.there = [...git.branches[git.branch]]; git.fetched = git.there; },
  repo_new_branch: ({ name }) => { git.branches[name] = [...git.branches[git.branch]]; git.branch = name; },
  repo_switch: ({ name }) => { git.branch = name; return git.branches[name].at(-1).text; },
  repo_incoming: ({ branch }) => {
    const here = git.branches[git.branch], other = branch ? git.branches[branch] : git.fetched;
    const base = here.findLast((v) => ids(other).includes(v.id));
    const kind = base === other.at(-1) ? 'none' : base === here.at(-1) ? 'forward' : 'merge';
    return { kind, id: other.at(-1).id, head: here.at(-1).id, theirs: other.at(-1).text, base: base?.text ?? null, count: 1 };
  },
  repo_forward: ({ id }) => { git.branches[git.branch] = [...git.fetched]; assert.equal(git.fetched.at(-1).id, id); return git.fetched.at(-1).text; },
  repo_merge: ({ text, message, id }) => { if (git.stuck) fail('others', 'Other files too.'); git.branches[git.branch].push(git.there.find((v) => v.id === id)); return version(text, message); },
};
let count = 0;
function version(text, message, list = git.branches[git.branch]) {
  const id = String(++count).padStart(40, '0');
  list.push({ id, text, message, parent: list.at(-1)?.id || null });
  return id;
}
window.__TAURI__ = { core: { invoke: async (name, args = {}) => { calls.push(name); return structuredClone(await answers[name](args)); } } };

const shell = await import('../src/shell.js');
const { state, setProject, serialize, undo, redo, mutate } = await import('../src/store.js');
if (!skip) await loadCore();
const { readProject, shown } = await import('../src/features/github/compare.js');
const { showRepository, known } = await import('../src/features/github/repository.js');
await import('../src/features/github/index.js');
await shell.stylesLoaded();
shell.start();

const wait = (ms = 15) => new Promise((r) => setTimeout(r, ms));
const example = readFileSync(new URL('../examples/configurations.electura', import.meta.url), 'utf8');
const part = (p, ref) => p.sheets.flatMap((s) => s.parts).find((x) => x.ref === ref);
const set = (ref, value) => mutate((p) => { part(p, ref).value = value; });
const value = (ref) => part(state.project, ref).value;
const changed = (text, ref, v) => { const p = readProject(text); part(p, ref).value = v; return JSON.stringify(p, null, 1) + '\n'; };
const buttons = (id) => document.getElementById(id).querySelectorAll('button');
async function press(label, id = 'repository') {
  const b = buttons(id).find((x) => x.textContent === label);
  assert.ok(b && b.getAttribute('disabled') === null, `${label} among ${buttons(id).map((x) => x.textContent)}`);
  b.click();
  await wait();
}
const says = () => document.getElementById('repository').textContent;

/** A linked project with one version here and in the other repository. */
async function begin(more = {}) {
  document.getElementById('repository').close();
  setProject(readProject(example), { name: 'board.electura', path: '/work/board.electura' });
  git = { linked: true, branch: 'main', branches: { main: [] }, there: [], fetched: [], remote: 'https://github.com/owner/name', author: { name: 'Ann', email: 'ann@example.com' }, token: '', ...more };
  version(serialize(), 'First version');
  git.there = [...git.branches.main];
  git.fetched = [...git.there];
  yes = true;
  calls.length = questions.length = 0;
}

test('linking asks the desktop app, and the page of the repository goes into the project', { skip }, async () => {
  await begin({ linked: false });
  await showRepository();
  assert.ok(says().includes('/work'));
  await press('Link to this repository…');
  assert.equal(state.project.meta.repository, 'https://github.com/owner/name');
  assert.ok(!serialize().includes('/work'), 'no folder of this computer');
});

test('a version takes the words of what changed', { skip }, async () => {
  await begin();
  set('R1', '2k2');
  await showRepository();
  assert.ok(says().includes('R1: value 1k → 2k2'));
  assert.ok(document.getElementById('repo-message').value.includes('R1'));
  await press('Commit');
  assert.equal(git.branches.main.length, 2);
  assert.ok(git.branches.main[1].message.includes('R1'));
  assert.deepEqual([state.dirty, git.branches.main[1].text === serialize()], [false, true]);
  assert.ok(says().includes('Everything is in a version'));
});

test('nothing is pushed but by the button, and a token is asked for when it is needed', { skip }, async () => {
  await begin();
  set('R1', '2k2');
  await showRepository();
  await press('Commit');
  await press('Look for new versions');
  await press('Compare with now');
  document.getElementById('compare-versions').close();
  git.branches.side = [...git.branches.main];
  assert.ok(!calls.includes('repo_push') && git.there.length === 1);
  await press('Push 1 version');
  assert.equal(git.there.length, 1);
  assert.ok(says().includes('Pushing needs a sign-in.'));
  const field = document.getElementById('repo-token');
  assert.equal(field.getAttribute('type'), 'password');
  field.value = 'made-up';
  field.closest = () => null;
  document.getElementById('repository').querySelector('form').dispatch('submit');
  await wait();
  assert.deepEqual([git.token, field.value], ['made-up', '']);
  assert.ok(!says().includes('made-up') && !serialize().includes('made-up') && !JSON.stringify(known()).includes('made-up'));
  await press('Push 1 version');
  assert.equal(git.there.length, 2);
  assert.equal(calls.filter((c) => c === 'repo_push').length, 2);
});

test('new versions are shown before they are taken over, and can be undone', { skip }, async () => {
  await begin();
  const before = serialize();
  version(changed(before, 'R2', '33k'), 'Theirs', git.there);
  await showRepository();
  await press('Look for new versions');
  set('C1', '1u');
  await press('Get 1 version');
  assert.ok(says().includes('Commit your changes first') && !shown());
  undo();
  await press('Get 1 version');
  assert.equal(shown().changes.length, 1);
  assert.notEqual(value('R2'), '33k');
  await press('Take over', 'compare-versions');
  assert.deepEqual([value('R2'), state.dirty], ['33k', false]);
  undo();
  assert.equal(serialize(), before);
});

test('both went on: the merge is chosen here and becomes a version', { skip }, async () => {
  await begin();
  const base = serialize();
  version(changed(changed(base, 'R2', '33k'), 'R1', '4k7'), 'Theirs', git.there);
  git.fetched = [...git.there];
  set('R1', '2k2');
  version(serialize(), 'Mine');
  const mine = serialize();
  await showRepository();
  await press('Get 1 version');
  assert.equal(shown().reply.open, 1);
  document.getElementById('compare-versions').querySelectorAll('input').filter((x) => x.getAttribute('type') === 'radio')[1].dispatch('change');
  // When it cannot be finished, the project is as it was.
  git.stuck = true;
  await press('Merge', 'compare-versions');
  assert.equal(serialize(), mine);
  assert.ok(document.getElementById('compare-versions').open);
  git.stuck = false;
  await press('Merge', 'compare-versions');
  assert.deepEqual([value('R1'), value('R2')], ['4k7', '33k']);
  assert.equal(git.branches.main.at(-1).text, serialize());
  await wait();
  assert.ok(!known().status.changed);
  undo();
  assert.equal(serialize(), mine);
});

test('going back to a version is one step to undo', { skip }, async () => {
  await begin();
  const first = serialize();
  set('R1', '2k2');
  const later = serialize();
  await showRepository();
  await press('Compare with now');
  await press('Go back to this version', 'compare-versions');
  assert.equal(serialize(), first);
  undo();
  assert.equal(serialize(), later);
  redo();
  assert.equal(git.branches.main.length, 1, 'the versions stay');
});

test('a file that was changed outside is shown, and nothing of it is lost', { skip }, async () => {
  await begin();
  set('R1', '2k2');
  const mine = serialize();
  git.disk = changed(example, 'R2', '33k');
  git.touched = true;
  await showRepository();
  await press('Commit');
  assert.equal(git.branches.main.length, 1);
  assert.ok(shown().title.includes('outside'));
  await press('Commit this window', 'compare-versions');
  await wait();
  assert.equal(git.branches.main.at(-1).text, mine);
  undo();
  assert.equal(value('R2'), '33k', 'what was in the file');
  undo();
  assert.equal(serialize(), mine);
});

test('branches: changes are committed first', { skip }, async () => {
  await begin();
  git.branches.side = [];
  git.branch = 'side';
  version(changed(serialize(), 'R1', '9k1'), 'On the side');
  git.branch = 'main';
  set('R2', '1k');
  await showRepository();
  const choose = async (name) => { const s = document.getElementById('repo-branch'); s.value = name; s.dispatch('change'); await wait(); };
  await choose('side');
  assert.ok(says().includes('Commit your changes first') && git.branch === 'main' && value('R2') === '1k');
  await press('Commit');
  await choose('side');
  assert.deepEqual([git.branch, value('R1'), state.file.path], ['side', '9k1', '/work/board.electura']);
});

test('a close event that comes late does not empty the dialog', { skip }, async () => {
  await begin();
  await showRepository();
  document.getElementById('repository').dispatch('close');
  assert.ok(known()?.status);
  await press('Compare with now');
  document.getElementById('compare-versions').dispatch('close');
  assert.ok(shown());
});
