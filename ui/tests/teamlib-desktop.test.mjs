// The library from an address, in the desktop app: the user agrees to it there, a token is asked for when
// it is wanted and goes to the key store only, and a library that wants none is used at once.
import test from 'node:test';
import assert from 'node:assert/strict';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';
import { databaseIn, filesOf, sharedFolder } from './team-fixture.mjs';
import { serve, stock } from './team-service.mjs';

const shared = sharedFolder(), service = await serve(stock(), { token: 'made-up-token' });
test.after(() => { shared.remove(); return service.close(); });
const asked = [], keys = new Map();
let agrees = true, next = null, kept = null;
const refuse = (kind, message) => { throw { kind, message }; }; // as the desktop app gives an error with a kind
const answers = {
  confirm: () => true, set_menus() {},
  team_address: ({ kind, address }) => (agrees ? (next = { kind, place: address }) : null),
  team_files: ({ new: n }) => { const { place } = n ? next : kept; if (/private/.test(place) && keys.get(place) !== 'made-up-token') refuse('sign-in', 'Getting the repository needs a sign-in that the repository accepts.'); return filesOf(shared.dir); },
  team_keep: () => { kept = next; }, team_forget: () => { kept = null; },
  repo_sign_in: ({ url, token }) => { keys.set(url, token); },
  team_token: ({ new: n, token }) => { keys.set((n ? next : kept).place, token); },
  team_request: async ({ new: n, path }) => {
    const { place } = n ? next : kept, token = keys.get(place);
    const r = await fetch(`${service.address}/v1/${path}`, { headers: token ? { authorization: `Token ${token}` } : {} });
    return { status: r.status, body: await r.text() };
  },
};
globalThis.window = { addEventListener() {}, devicePixelRatio: 1, __TAURI__: { core: { invoke: async (c, a) => { asked.push([c, a]); return answers[c](a); } }, event: { listen() {} } } };
installPage();
globalThis.indexedDB = databaseIn(new Map());
if (!skip) await loadCore();
const shell = await import('../src/shell.js');
const model = await import('../src/features/teamlib/model.js');
const { setProject, blankProject } = await import('../src/store.js');
await import('../src/features/teamlib/index.js');
await shell.stylesLoaded();
shell.start();
setProject(blankProject());

const dialog = document.getElementById('team-library');
const until = async (ready) => { for (let i = 0; i < 300 && !ready(); i++) await new Promise((r) => setTimeout(r, 5)); assert.ok(ready(), `it never came: ${dialog.textContent}`); };
const button = (text) => dialog.querySelectorAll('button').find((b) => b.textContent.startsWith(text));
const type = (label, value) => { const el = dialog.querySelectorAll('input').find((i) => i.getAttribute('aria-label') === label); el.value = value; el.dispatch('input', { target: el }); };
const useGit = (address) => { shell.openDialog('team-library'); type('Address of a git repository', address); button('Use it').click(); };

test('nothing is fetched from an address the user does not agree to', { skip }, async () => {
  agrees = false;
  useGit('https://example.com/a/parts');
  await new Promise((r) => setTimeout(r, 30));
  assert.ok(!asked.some(([c]) => c === 'team_files'));
  assert.equal(model.inUse(), null);
  agrees = true;
});

test('a token is asked for when the repository wants one', { skip }, async () => {
  useGit('https://example.com/a/private');
  await until(() => /needs a sign-in/.test(dialog.textContent));
  assert.equal(kept, null, 'what cannot be read is not kept');
  const field = dialog.querySelectorAll('input').find((i) => i.getAttribute('aria-label') === 'Token');
  assert.equal(field.getAttribute('type') || field.type, 'password');
  field.value = 'made-up-token';
  button('Use this token').click();
  await until(() => /Example Works is in use, from a git repository/.test(dialog.textContent));
  assert.equal(kept.place, 'https://example.com/a/private');
  assert.equal(asked.filter(([, a]) => JSON.stringify(a || '').includes('made-up-token')).length, 1, 'it goes to the key store, once');
  // It is not accepted any more: a refresh asks again, and the last copy stays.
  keys.clear();
  button('Refresh').click();
  await until(() => /needs a sign-in/.test(dialog.textContent));
  assert.equal(model.allParts().length, 4);
  button('Not now').click();
  await until(() => /The last refresh did not work/.test(dialog.textContent));
});

test('a web service is asked by the desktop app, which has the token', { skip }, async () => {
  await model.forget();
  asked.length = 0;
  keys.clear();
  shell.openDialog('team-library');
  type('Address of a web service', 'https://parts.example.com/v1');
  dialog.querySelectorAll('button').filter((b) => b.textContent.startsWith('Use it'))[1].click();
  await until(() => /wants a token/.test(dialog.textContent));
  dialog.querySelectorAll('input').find((i) => i.getAttribute('aria-label') === 'Token').value = 'made-up-token';
  button('Use this token').click();
  await until(() => /is in use, from a web service/.test(dialog.textContent));
  assert.match(dialog.textContent, /2 approved parts, and 1 that may not be used/);
  assert.deepEqual(kept, { kind: 'web', place: 'https://parts.example.com/v1' });
  assert.deepEqual([...new Set(asked.filter(([c]) => c === 'team_request').map(([, a]) => a.new))], [true]);
  button('Refresh').click();
  await until(() => /nothing has changed/.test(dialog.textContent));
  assert.equal(asked.at(-1)[1].new, false);
  // From the menu, without the window: it opens when a token is wanted.
  keys.clear();
  dialog.close();
  shell.entries('menu').find((m) => m.label === 'Refresh the library').action();
  await until(() => dialog.open && /wants a token/.test(dialog.textContent));
});
