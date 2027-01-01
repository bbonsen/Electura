// The help: every menu entry, tool, panel, window, command and finding has its page, and the pages hold
// together. When this fails for something new, write about it in docs/help and name it in a mark there;
// ui/src/features/README.md says how.
import test, { after } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { startApp } from './app.mjs';

const repo = new URL('../../', import.meta.url);
const read = (path) => readFileSync(new URL(path, repo), 'utf8');

const { page, errors } = await startApp();
const shell = await import('../src/shell.js');
const { state, setMode, setTool } = await import('../src/store.js');
const text = await import('../src/features/help/text.js');
const { everywhere, keysAsText, keyGroups } = await import('../src/features/help/keys.js');
const { makeIndex, search, excerpt } = await import('../src/features/help/search.js');
const { topicNow } = await import('../src/features/help/index.js');
const symbolTools = (await import('../src/libedit/symbol.js')).TOOLS, footprintTools = (await import('../src/libedit/footprint.js')).TOOLS;
const { help } = await import('../../scripts/help.mjs');
after(() => setTimeout(() => process.exit(), 50)); // timers of the app keep Node running

const made = help();
const pages = Object.entries(made.pages).map(([name, t]) => text.readPage(name, t));
const byName = new Map(pages.map((p) => [p.name, p]));
const topics = text.topicsOf(pages);

/** The codes a check can give, from its source. */
const CHECKS = {
  erc: ['electura-core/src/erc.rs', 'electura-core/src/netlist.rs'],
  drc: ['electura-core/src/drc.rs'],
  library: ['electura-core/src/libcheck.rs'],
  fab: ['electura-fab/src/check.rs'],
  fmeda: ['electura-fmeda/src/check.rs'],
  voltage: ['electura-sim/src/report.rs'],
  heat: ['electura-sim/src/thermal/words.rs'],
  simulation: ['electura-spice/src/plan.rs', 'electura-spice/src/run.rs'],
  team: ['electura-parts/src/team/check.rs'],
};
/** A code stands after its severity, after `code:`, or with its message in a pair. */
const CODE = /\b(?:Error|Warning|Info)\b(?:\s*\}\s*else\s*\{\s*Severity::\w+)?\s*\}?\s*,\s*(?:code:\s*)?"([a-z][a-z-]*)"|\bcode:\s*"([a-z][a-z-]*)"|\("([a-z][a-z-]*)",\s*format!|\babout\(\s*"([a-z][a-z-]*)"|\("[a-z]+", "([a-z]+-[a-z-]+)"\)/g;
/** Pairs in the voltage drop that name a kind of copper. */
const NO_CODES = new Set(['via', 'pad']);
const codesOf = (files) => new Set(files.flatMap((f) => [...read(`crates/${f}`).split('#[cfg(test)]')[0].matchAll(CODE)].map((m) => m.slice(1).find(Boolean))).filter((c) => !NO_CODES.has(c)));

/** Everything that needs a page. */
function wanted() {
  const out = [];
  for (const m of everywhere('menu')) out.push(`menu/${shell.entryId(m)}`);
  for (const t of everywhere('tools')) for (const mode of t.mode ? [t.mode] : ['schematic', 'board']) out.push(`tool/${mode}/${t.id}`);
  for (const p of everywhere('panels')) out.push(`panel/${p.id}`);
  for (const d of everywhere('dialogs')) out.push(`dialog/${d.id}`);
  for (const c of everywhere('commands')) out.push(`command/${c.id}`);
  for (const [editor, tools] of [['symbol-editor', symbolTools], ['footprint-editor', footprintTools]]) out.push(`dialog/${editor}`, ...tools.filter((t) => t.id).map((t) => `tool/${editor}/${t.id}`));
  for (const [check, files] of Object.entries(CHECKS)) for (const code of codesOf(files)) out.push(`finding/${check}/${code}`);
  return [...new Set(out)];
}

test('the whole app starts in Node, with every feature', () => {
  assert.deepEqual(errors.filter((e) => !/User libraries are unavailable/.test(e)), []);
  assert.ok(everywhere('menu').length > 40 && everywhere('tools').length > 20, 'the menus and tools are there');
});

test('every menu entry, tool, panel, window, command and finding has a page', () => {
  const missing = wanted().filter((t) => !topics.has(t));
  assert.deepEqual(missing, [], `Nothing in docs/help names:\n${missing.join('\n')}`);
});

test('no page names something that is not there', () => {
  const known = new Set(wanted());
  const gone = [...topics].filter(([t]) => !known.has(t)).map(([t, at]) => `${at.page}.md: ${t}`);
  assert.deepEqual(gone, []);
});

test('the codes of the checks are found in their sources', () => {
  const count = (c) => codesOf(CHECKS[c]).size;
  // A check written in another way would give few or none, and go unnoticed.
  for (const [check, least] of Object.entries({ erc: 27, drc: 29, library: 20, fab: 14, fmeda: 17, voltage: 8, heat: 9, simulation: 14, team: 5 })) assert.ok(count(check) >= least, `${check}: ${count(check)} codes`);
  // Every literal that looks like a code of two words and stands in a check is one, or is in this list.
  const other = { erc: [], drc: [], library: [], fab: [], fmeda: [], voltage: [], heat: [], simulation: [], team: [] };
  for (const [check, files] of Object.entries(CHECKS)) {
    const codes = codesOf(files);
    const like = files.flatMap((f) => [...read(`crates/${f}`).split('#[cfg(test)]')[0].matchAll(/^(?!\s*\/\/).*?(?:issue|add|say|parts|located)\(\s*(?:Severity::\w+|Error|Warning|Info)\s*,\s*"([a-z]+(?:-[a-z]+)+)"/gm)].map((m) => m[1]));
    assert.deepEqual(like.filter((c) => !codes.has(c) && !other[check].includes(c)), [], check);
  }
});

test('each topic has one place, and a page of its own opens where the button says', () => {
  const places = pages.flatMap((p) => p.sections.flatMap((s) => s.topics.map((t) => [t, `${p.name}#${s.id}`])));
  const twice = places.filter(([t], i) => places.findIndex((x) => x[0] === t) !== i);
  assert.deepEqual(twice, []);
});

test('links lead to a page and a heading that are there, and every page can be reached', () => {
  const bad = [], reached = new Set(['README']);
  const todo = ['README'];
  for (const p of pages) for (const s of p.sections) for (const to of text.linksIn(s.blocks)) {
    const there = text.target(to, p.name);
    if (!there) { if (!/^https:\/\//.test(to)) bad.push(`${p.name}: ${to}`); continue; }
    const page = byName.get(there.page);
    if (!page || (there.section && !page.sections.some((x) => x.id === there.section))) bad.push(`${p.name}: ${to}`);
    // On GitHub a link to another page needs the ending of the file.
    else if (there.page !== p.name && !/\.md(#|$)/.test(to)) bad.push(`${p.name}: ${to} has no .md`);
  }
  while (todo.length) for (const s of byName.get(todo.pop()).sections) for (const to of text.linksIn(s.blocks)) {
    const there = text.target(to, 'README');
    if (there && !reached.has(there.page) && byName.has(there.page)) { reached.add(there.page); todo.push(there.page); }
  }
  assert.deepEqual(bad, []);
  assert.deepEqual(pages.map((p) => p.name).filter((n) => !reached.has(n)), []);
  assert.deepEqual(readdirSync(new URL('docs/help/', repo)).filter((f) => !f.endsWith('.md')), [], 'only pages are in docs/help');
});

test('a page begins with its title, and keeps to the Markdown the app can show', () => {
  for (const [name, t] of Object.entries(made.pages)) {
    assert.match(t, /^# \S/, name);
    assert.equal(t.match(/^# /gm).length, 1, `${name} has one title`);
    const shown = pages.find((p) => p.name === name).sections.map((s) => text.textOf(s.blocks)).join('\n');
    assert.ok(!/\]\(|\*\*|<!--|-->|^#/m.test(shown), `${name}: ${/.*(\]\(|\*\*|<!--|-->|^#).*/m.exec(shown)?.[0].slice(0, 120)}`);
  }
});

test('what the pages call menu entries is what the menus call them', () => {
  const labels = new Set([...everywhere('menu').map((m) => m.label), 'Board', 'Schematic']);
  const wrong = [];
  for (const [name, t] of Object.entries(made.pages)) {
    for (const [, menu, said] of t.replace(/\s*\n\s*/g, ' ').matchAll(/\*\*(File|Tools|Help) ▸ ([^*]+?)\*\*/g)) {
      const all = [...labels].some((l) => l === said || l.replace(/…$/, '') === said);
      if (!all) wrong.push(`${name}: ${menu} ▸ ${said}`);
    }
  }
  assert.deepEqual(wrong, []);
});

test('the list of keys in docs/help/keys.md is the one of the registry', () => {
  const now = read('docs/help/keys.md');
  const next = now.replace(/<!-- keys -->[\s\S]*<!-- \/keys -->/, () => `<!-- keys -->\n${keysAsText()}<!-- /keys -->`);
  if (process.env.UPDATE_KEYS) writeFileSync(new URL('docs/help/keys.md', repo), next);
  else assert.equal(now, next, 'Run: UPDATE_KEYS=1 node --test ui/tests/help.test.mjs');
});

test('the keys that the drawings read themselves are in the list', () => {
  const listed = (mode, group) => new Set(everywhere('keys').filter((k) => (!mode || k.mode === mode) && (!group || group.includes(k.group))).flatMap((k) => k.key.split(' / ')).map((k) => k.replace(/^((Ctrl|Shift|Alt)\+)+/, '').toLowerCase()));
  const reads = (path) => new Set([...read(path).matchAll(/(?:\bkey|\bk|e\.key(?:\.toLowerCase\(\))?) === '([^']+)'|case '([^']+)':/g)].map((m) => (m[1] || m[2]).toLowerCase()));
  const said = { ' ': 'space', delete: 'del', escape: 'esc' };
  /** Read elsewhere, or not a key for people: see the file. */
  const elsewhere = { 'ui/src/editor.js': ['o', 's', 'n', 'parts', 'wires', 'labels', 'blocks', 'flags', 'texts', 'drawings'], 'ui/src/board/editor.js': ['o', 's', 'n'] };
  for (const [path, have] of [
    ['ui/src/editor.js', listed('schematic')],
    ['ui/src/board/editor.js', listed('board')],
    ['ui/src/board/route/tools.js', listed('board')],
    ['ui/src/libedit/surface.js', listed(null, ['In the symbol and footprint editors', 'In the symbol editor', 'In the footprint editor'])],
  ]) {
    const all = new Set([...have, ...everywhere('tools').map((t) => t.key?.toLowerCase())]);
    const missing = [...reads(path)].map((k) => said[k] || k).filter((k) => !all.has(k) && !(elsewhere[path] || []).includes(k));
    assert.deepEqual(missing, [], path);
  }
});

test('the version is the same wherever it stands', () => {
  const version = JSON.parse(read('package.json')).version;
  assert.equal(made.version, version);
  assert.equal(/^version = "([^"]+)"/m.exec(read('Cargo.toml').split('[workspace.package]')[1] || read('crates/electura-app/Cargo.toml'))?.[1], version);
  const tauri = JSON.parse(read('crates/electura-app/tauri.conf.json')).version;
  if (tauri && !/package\.json$/.test(tauri)) assert.equal(tauri, version);
});

test('nothing about a person or a computer is in the pages', () => {
  for (const [name, t] of Object.entries(made.pages)) assert.ok(!/\/Users\/|\/home\/|[\w.]+@[\w-]+\.\w/.test(t), name);
});

// ---- the viewer --------------------------------------------------------------------------------------

const $ = (id) => document.getElementById(id);
const soon = () => new Promise((r) => setTimeout(r, 20));
const press = (key, more = {}) => page.key({ key, stopImmediatePropagation() {}, stopPropagation() {}, ...more });
const sectionNow = () => $('help-beside').querySelector('.found')?.dataset.section;
const choose = async (label) => { everywhere('menu').find((m) => m.label === label).action(); await soon(); };

test('the question mark opens the page for the tool in hand, and closes it again', async () => {
  setMode('schematic');
  setTool('wire');
  assert.equal(topicNow(), 'tool/schematic/wire');
  press('?');
  await soon();
  assert.equal($('help-beside').hidden, false);
  assert.equal(sectionNow(), 'wires');
  setTool('bus');
  press('?');
  await soon();
  assert.equal(sectionNow(), 'buses', 'another tool, another page');
  press('?');
  await soon();
  assert.equal($('help-beside').hidden, true);
  setTool('select');
});

test('the Help menu has its entries, and each one shows a page', async () => {
  const menu = everywhere('menu').filter((m) => m.menu === 'help');
  assert.ok(menu.length >= 6);
  for (const [label, title] of [['First steps', 'First steps'], ['All pages', 'Help'], ['Keys', 'Keys'], ['About Electura', 'About Electura']]) {
    await choose(label);
    assert.equal($('help-beside').querySelector('h1').textContent, title);
  }
  assert.match($('help-beside').textContent, new RegExp(`Version ${made.version.replaceAll('.', '\\.')}`));
});

test('the list of keys in the app is made from the registry', async () => {
  await choose('Keys');
  const rows = $('help-beside').querySelectorAll('.help-keys').flatMap((g) => g.children);
  assert.equal(rows.length, keyGroups().reduce((n, g) => n + g.rows.length, 0));
  shell.register({ id: 'later', commands: [{ id: 'later', title: 'Came later', key: 'Ctrl+Alt+9', run() {} }] });
  await choose('Keys');
  assert.match($('help-beside').textContent, /Came later/);
});

test('links, back and forward', async () => {
  await choose('All pages');
  const link = $('help-beside').querySelectorAll('.help-go').find((b) => b.textContent === 'Fabrication files');
  link.click();
  assert.equal($('help-beside').querySelector('h1').textContent, 'Fabrication files');
  const [back, on] = $('help-beside').querySelectorAll('.help-head button');
  back.click();
  assert.equal($('help-beside').querySelector('h1').textContent, 'Help');
  on.click();
  assert.equal($('help-beside').querySelector('h1').textContent, 'Fabrication files');
});

test('over an open window the help is a window itself', async () => {
  $('help-beside').querySelectorAll('.help-head button').at(-1).click();
  shell.openDialog('assistant-setup');
  assert.equal(topicNow(), 'dialog/assistant-setup');
  shell.help('dialog/assistant-setup');
  await soon();
  assert.equal($('help').open, true);
  assert.equal($('help').querySelector('.found').dataset.section, 'choose-a-service');
  press('?');
  await soon();
  assert.equal($('help').open, false, 'the same key closes it');
  $('assistant-setup').close();
  assert.equal($('help-beside').hidden, true);
});

test('a window that opens again before the browser says it was closed keeps its page', async () => {
  await choose('First steps');
  shell.openDialog('assistant-setup');
  shell.help('dialog/assistant-setup');
  await soon();
  $('help').dispatch('close'); // late, from the time before
  assert.ok($('help').querySelector('h1'));
  $('help').close();
  $('assistant-setup').close();
  assert.ok($('help-beside').querySelector('h1'), 'and it goes back beside the drawing');
});

test('what the check before fabrication passes on leads to the page of the design rule check', async () => {
  shell.help('finding/fab/annular-ring');
  await soon();
  assert.equal($('help-beside').querySelector('h1').textContent, 'The design rule check');
  assert.equal(sectionNow(), 'holes-and-vias');
});

test('every window of a feature has a button to its page', () => {
  const sources = (dir) => readdirSync(new URL(dir, repo), { withFileTypes: true }).flatMap((f) => (f.isDirectory() ? sources(`${dir}${f.name}/`) : /\.js$/.test(f.name) && !/\.min\./.test(f.name) ? [read(dir + f.name)] : []));
  const all = sources('ui/src/').join('\n');
  // The help has none to itself, and the list of commands closes with the first key.
  const without = everywhere('dialogs').map((d) => d.id).filter((id) => !['help', 'palette'].includes(id) && !new RegExp(`helpButton\\((?:'dialog/${id}'|\`dialog/)`).test(all));
  assert.deepEqual(without, []);
});

test('search finds what people look for', () => {
  const index = makeIndex(pages);
  const first = (q) => { const r = search(index, q)[0]; return r && `${r.page}#${r.section}`; };
  for (const [q, want] of [
    ['gerber', 'fabrication'], ['mirror', null], ['wire', 'schematic#wires'], ['pour', null], ['zone', 'board#copper-zones'], ['meander', 'board#make-a-track-longer'],
    ['stock', 'parts'], ['token', null], ['kicad', 'import-export#kicad'], ['undo', 'files#undo'], ['thermal bridge', null], ['ASIL', 'fmeda'], ['STEP', null], ['github', 'versions'],
  ]) {
    const got = first(q);
    if (want) assert.ok(got?.startsWith(want), `${q}: ${got}`);
  }
  assert.equal(search(index, 'xyzzyx').length, 0);
  assert.equal(search(index, '   ').length, 0);
});

test('an excerpt marks the words that were found', () => {
  assert.deepEqual(excerpt('Press Route to begin', ['route']), [['Press ', false], ['Route', true], [' to begin', false]]);
});

test('headings get the anchors GitHub gives them', () => {
  assert.equal(text.slug('What is left: pins & pads?'), 'what-is-left-pins--pads');
  const p = text.readPage('x', '# T\n\n## Same\n\na\n\n## Same\n\nb\n');
  assert.deepEqual(p.sections.map((s) => s.id), ['t', 'same', 'same-1']);
});

test('the parts of a page are read', () => {
  const p = text.readPage('x', '# T\n\n<!-- help\ntool/a/b\n-->\n\nOne `A`\ntwo **b** [c](y.md#z).\n\n* x\n  y\n* z\n\n| K | D |\n|---|---|\n| a | b |\n\n```\n# no heading\n```\n');
  assert.deepEqual(p.sections[0].topics, ['tool/a/b']);
  assert.deepEqual(p.sections[0].blocks.map((b) => Object.keys(b)[0]), ['p', 'list', 'table', 'pre']);
  assert.equal(text.textOf(p.sections[0].blocks), 'One A two b c. x y z K D a b # no heading');
  assert.deepEqual(text.target('y.md#z', 'x'), { page: 'y', section: 'z' });
  assert.equal(text.target('https://example.org', 'x'), null);
});
