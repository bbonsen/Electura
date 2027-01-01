// The shell: registering a feature, and what of it shows where.
import test from 'node:test';
import assert from 'node:assert/strict';
import { installPage } from './dom.mjs';

const page = installPage();
const shell = await import('../src/shell.js');
const { state, setMode, setProject, blankProject, setBoardTool, setTool } = await import('../src/store.js');
const $ = (id) => document.getElementById(id);
const calls = [];
const did = (what) => (...args) => { calls.push([what, ...args]); };

shell.register({
  id: 'base',
  tools: [
    { id: 'select', mode: 'board', icon: 'select', tip: 'Select', key: 'V' },
    { id: 'route', mode: 'board', icon: 'route', tip: 'Route', key: 'W', hint: 'Click a pad' },
    { id: 'select', mode: 'schematic', icon: 'select', tip: 'Select', key: 'V' },
  ],
  menu: [
    { menu: 'file', group: 'export', label: 'Export', action: did('export') },
    { menu: 'file', group: 'project', label: 'Save', key: 'Ctrl+S', action: did('save') },
  ],
  panels: [
    { id: 'layers', side: 'left', mode: 'board', title: 'Layers', draw: (el) => el.replaceChildren('layers') },
    { id: 'props', side: 'right', title: 'Properties', draw: (el) => el.replaceChildren('props') },
    { id: 'drc', side: 'bottom', mode: 'board', title: 'Check', status: () => ({ kind: 'warn', badge: 2, text: '2 findings' }), draw: (el) => el.replaceChildren('drc') },
  ],
});
shell.start();
setProject(blankProject());
shell.refresh();

test('entries that are wrong or taken are refused, and nothing of the feature is added', () => {
  const count = () => ['menu', 'tools', 'panels', 'commands', 'shortcuts', 'overlays', 'dialogs'].map((k) => shell.entries(k, 'board').length).join();
  const before = count();
  const bad = [
    [{ id: 'base' }, /id of its own/],
    [{}, /id of its own/],
    [{ id: 'a', menus: [] }, /knows no "menus"/],
    [{ id: 'a', commands: [{ id: 'ok', title: 'Fine', run() {} }], menu: [{ menu: 'edit', label: 'x', action() {} }] }, /one of the menus/],
    [{ id: 'a', panels: [{ id: 'props', side: 'right', draw() {} }] }, /there already/],
    [{ id: 'a', panels: [{ id: 'p', side: 'top', draw() {} }] }, /side/],
    [{ id: 'a', tools: [{ id: 'x', mode: 'board', key: 'w' }] }, /key w, which belongs to "route"/],
    [{ id: 'a', commands: [{ id: 'x', title: 'X', key: 'Shift+Ctrl+P', run() {} }] }, /key Shift\+Ctrl\+P/],
    [{ id: 'a', commands: [{ id: 'x', title: 'X' }] }, /run/],
    [{ id: 'a', overlays: [{ id: 'x' }] }, /draw/],
    [{ id: 'a', commands: [{ id: 'x', title: '1', run() {} }, { id: 'x', title: '2', run() {} }] }, /there already/],
  ];
  for (const [feature, message] of bad) assert.throws(() => shell.register(feature), message);
  assert.equal(count(), before);
});

test('a key may be used once per editor', () => {
  shell.register({ id: 'sch-only', tools: [{ id: 'wire', mode: 'schematic', icon: 'wire', tip: 'Wire', key: 'W' }] });
  assert.equal(shell.entries('tools', 'schematic').at(-1).id, 'wire');
});

test('the menu keeps its groups in order and shows only what is possible', () => {
  let ready = false;
  shell.register({ id: 'menus', menu: [
    { menu: 'tools', group: 'Placement', label: 'Place', mode: 'board', action: did('place') },
    { menu: 'file', group: 'export', label: 'Gerber', order: -1, when: () => ready, action: did('gerber') },
  ] });
  setMode('schematic');
  const labels = (id) => shell.menuItems(id).map((x) => x.label || x.heading || '-');
  assert.deepEqual(labels('file'), ['Save', '-', 'Export', 'Export']);
  assert.equal($('btn-tools'), null, 'a menu without entries does not show');
  ready = true;
  assert.deepEqual(labels('file'), ['Save', '-', 'Export', 'Gerber', 'Export']);
  setMode('board');
  assert.ok($('btn-tools'));
  assert.deepEqual(labels('tools'), ['Placement', 'Place']);
});

test('the menu bar of the system has the same entries', async () => {
  const done = [];
  shell.register({ id: 'for-the-system', menu: [
    { menu: 'file', group: 'project', label: 'Keep', key: 'Ctrl+Alt+K', action: () => done.push('keep') },
    { menu: 'file', group: 'export', label: 'Parcel', action: () => done.push('parcel') },
    { menu: 'tools', group: 'Odd', label: 'Letters', key: 'Alt+Q', action: () => done.push('letters') },
    { menu: 'tools', group: 'Odd', label: 'Not now', when: () => false, action: () => done.push('no') },
  ] });
  const [file, tools, help] = shell.systemMenus();
  assert.deepEqual([file.label, tools.label], ['File', 'Tools']);
  assert.equal(help, undefined, 'a menu without entries stays away');
  assert.deepEqual(file.items.find((x) => x.label === 'Keep'), { id: 'file/project/Keep', label: 'Keep', key: 'Ctrl+Alt+K' });
  assert.deepEqual(file.items.find((x) => x.label === 'Export').items.find((x) => x.label === 'Parcel'), { id: 'file/export/Parcel', label: 'Parcel' });
  const odd = tools.items.slice(tools.items.findIndex((x) => x.heading === 'Odd'));
  assert.deepEqual(odd.slice(0, 2), [{ heading: 'Odd' }, { id: 'tools/Odd/Letters', label: 'Letters' }], 'a key without Ctrl stays out, and so does what is not possible');
  assert.ok(!odd.some((x) => x.label === 'Not now'));
  for (const id of ['file/project/Keep', 'tools/Odd/Not now', 'nothing']) shell.pickFromSystem(id);
  const dialog = document.createElement('dialog');
  dialog.open = true;
  document.body.append(dialog);
  shell.pickFromSystem('file/export/Parcel');
  dialog.remove();
  await null;
  assert.deepEqual(done, ['keep'], 'not under an open dialog');
});

test('panels follow the editor, and the right side has tabs when there are two', () => {
  setMode('schematic');
  assert.equal($('layers'), null);
  assert.equal($('right-body').textContent, 'props');
  assert.equal($('right-tabs').children.length, 0);
  setMode('board');
  assert.equal($('layers').textContent, 'layers');
  let open = false;
  shell.register({ id: 'more', panels: [{ id: 'more', side: 'right', title: 'More', when: () => open, draw: (el) => el.replaceChildren('more') }] });
  shell.showPanel('more');
  assert.equal($('right-body').textContent, 'props', 'a panel that is not possible cannot be shown');
  open = true;
  shell.showPanel('more');
  assert.equal($('right-body').textContent, 'more');
  assert.deepEqual($('right-tabs').children.map((b) => b.textContent), ['Properties', 'More']);
  open = false;
  shell.refresh();
  assert.equal($('right-body').textContent, 'props', 'and back when it goes');
});

test('the list at the bottom shows its status and changes with the panel chosen', () => {
  setMode('board');
  assert.equal($('check-badge').textContent, '2');
  assert.match($('issues-head').textContent, /Check.*2 findings/);
  shell.register({ id: 'timing', panels: [{ id: 'timing', side: 'bottom', mode: 'board', title: 'Timing', order: 1, status: () => ({ kind: 'error', badge: 9, text: 'late' }), draw: (el) => el.replaceChildren('timing') }] });
  assert.equal($('issues-list').textContent, 'drc');
  shell.showPanel('timing');
  assert.equal($('issues-list').textContent, 'timing');
  assert.equal($('check-badge').textContent, '2', 'the badge stays with the first list');
});

test('a panel that fails leaves the others alone', (t) => {
  t.mock.method(console, 'error', () => {});
  let there = true;
  shell.register({ id: 'broken', panels: [{ id: 'broken', side: 'left', title: 'Broken', order: -1, when: () => there, draw() { throw new Error('oops'); } }] });
  shell.refresh();
  assert.equal($('layers').textContent, 'layers');
  assert.ok(console.error.mock.callCount() > 0);
  there = false;
  shell.refresh();
});

test('a panel is drawn when it comes on screen, not before', () => {
  const drawn = [];
  setMode('schematic');
  shell.register({ id: 'late', panels: [{ id: 'late', side: 'left', mode: 'board', title: 'Late', on: ['drc'], draw: (el) => drawn.push(el.isConnected) }] });
  setMode('board');
  assert.deepEqual([...new Set(drawn)], [true]);
});

test('tools: toolbar with dividers, hint, keys and pointer', () => {
  setMode('board');
  shell.register({ id: 'tool', tools: [{ id: 'mark', mode: 'board', group: 'x', icon: 'M0 0h4', tip: 'Mark', key: 'M', hint: 'Mark it', opts: { size: 2 }, pointer: did('pointer'), press: (e) => e.key === 'q' }] });
  assert.deepEqual($('toolbar').children.map((b) => b.dataset.tool || '|'), ['select', 'route', '|', 'mark']);
  assert.equal(shell.toolKey('w'), true);
  assert.equal(state.pcb.tool, 'route');
  assert.equal($('hint').textContent, 'Click a pad');
  assert.equal(shell.toolPointer('down', {}), false, 'tools without pointer() leave it to the editor');
  assert.equal(shell.toolKey('m'), true);
  assert.deepEqual(state.pcb.toolOpts, { size: 2 });
  assert.equal(shell.toolPointer('down', { x: 1 }), true);
  assert.deepEqual(calls.at(-1), ['pointer', 'down', { x: 1 }]);
  assert.deepEqual([shell.toolPress({ key: 'q' }), shell.toolPress({ key: 'z' })], [true, false]);
  assert.equal(shell.toolKey('#'), false);
  setBoardTool('select');
  setTool('select');
});

test('keys reach menu entries, commands and shortcuts', () => {
  shell.register({ id: 'keys', commands: [
    { id: 'k', title: 'Key', key: 'Ctrl+Shift+K', run: did('k') }, { id: 'alt', title: 'Alt', key: 'Alt+S', run: did('alt') },
    { id: 'q', title: 'Help', key: '?', run: did('help') },
  ] });
  const last = () => calls.at(-1)[0];
  assert.ok(page.key({ key: 'K', shiftKey: true, metaKey: true })); assert.equal(last(), 'k');
  assert.ok(page.key({ key: 'ß', code: 'KeyS', altKey: true })); assert.equal(last(), 'alt');
  assert.ok(page.key({ key: '?', shiftKey: true })); assert.equal(last(), 'help');
  assert.ok(page.key({ key: 's', ctrlKey: true })); assert.equal(last(), 'save');
  assert.equal(page.key({ key: 's' }), false);
  assert.equal(page.key({ key: 's', ctrlKey: true, defaultPrevented: true }), false, 'the drawing comes first');
  assert.ok(page.key({ key: 'F1' })); assert.equal(state.mode, 'schematic');
  assert.ok(page.key({ key: 'F2' })); assert.equal(state.mode, 'board');
});

test('the command palette finds menu entries, tools and commands', () => {
  setMode('board');
  shell.openDialog('palette');
  const dialog = $('palette'), input = dialog.querySelector('input');
  const rows = () => dialog.querySelectorAll('.row').map((r) => r.querySelector('.name').textContent);
  assert.ok(rows().includes('Export: Gerber') && rows().includes('Tool: Route') && rows().includes('Key'), rows().join());
  input.value = 'rou';
  input.dispatch('input');
  assert.deepEqual(rows(), ['Tool: Route']);
  input.dispatch('keydown', { key: 'Enter' });
  assert.equal(dialog.open, false);
  assert.equal(state.pcb.tool, 'route');
});

test('overlays: drawn in their editor, can be hidden, a broken one only once', (t) => {
  t.mock.method(console, 'error', () => {});
  setMode('board');
  const drawn = [];
  const ctx = { save() {}, restore() {} };
  shell.register({ id: 'over', overlays: [
    { id: 'bad', mode: 'board', draw() { drawn.push('bad'); throw new Error('no'); } },
    { id: 'heat', mode: 'board', title: 'Heat', draw: () => drawn.push('heat') }, { id: 'sheet', mode: 'schematic', draw: () => drawn.push('sheet') },
  ] });
  shell.drawOverlays('board', ctx, {});
  shell.drawOverlays('board', ctx, {});
  state.pcb.hidden.add('overlay:heat');
  shell.drawOverlays('board', ctx, {});
  assert.deepEqual(drawn, ['bad', 'heat', 'heat']);
  // The sheet may repaint while the board is showing.
  shell.drawOverlays('schematic', ctx, {});
  assert.equal(drawn.at(-1), 'sheet');
});

test('with the select tool an overlay has the pointer from its mark until the button goes up', () => {
  const got = [];
  let mark = true;
  shell.register({ id: 'marks', overlays: [{ id: 'marks', mode: 'board', draw() {}, pointer: (kind) => { got.push(kind); return mark; }, press: (e) => e.key === 'Delete' }] });
  setMode('board');
  setBoardTool('select');
  assert.equal(shell.toolPointer('move', {}), false);
  assert.deepEqual([shell.toolPointer('down', {}), shell.toolPointer('move', {}), shell.toolPointer('up', {}), shell.toolPointer('move', {})], [true, true, true, false]);
  assert.deepEqual(got.splice(0), ['down', 'move', 'up']);
  mark = false;
  assert.equal(shell.toolPointer('down', {}), false);
  assert.equal(shell.toolPointer('up', {}), false);
  assert.deepEqual(got.splice(0), ['down']);
  assert.deepEqual([shell.toolPress({ key: 'Delete' }), shell.toolPress({ key: 'x' })], [true, false]);
  setBoardTool('route');
  assert.deepEqual([shell.toolPointer('down', {}), shell.toolPress({ key: 'Delete' }), got.length], [false, false, 0]);
  setBoardTool('select');
});
