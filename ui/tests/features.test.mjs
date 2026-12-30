// A feature in a folder of its own, and proposals, both with the real core.
import test from 'node:test';
import assert from 'node:assert/strict';
import { installPage } from './dom.mjs';
import { loadCore, skip } from './wasm.mjs';

installPage();
const shell = await import('../src/shell.js');
const { call } = await import('../src/core.js');
const { state, setMode, setProject, blankProject, mutate, undo } = await import('../src/store.js');
const { initProposals, showProposal } = await import('../src/proposal/index.js');
const { itemAt, itemOf, isBoardItem } = await import('../src/proposal/preview.js');
const { blankBoard } = await import('../src/board/model.js');
const $ = (id) => document.getElementById(id);

if (!skip) await loadCore();
initProposals();
await import('../src/features/_sample/index.js');
await shell.stylesLoaded();
shell.start();

const comp = (ref, x, more = {}) => ({ ref, footprint: 'f', x, y: 5, ...more });
function open() {
  const p = blankProject('Test');
  p.footprints.f = { id: 'f', name: 'F', pads: [], graphics: [] };
  p.board = { ...blankBoard(), outline: [[0, 0], [40, 0], [40, 20], [0, 20]], components: [comp('R1', 5), comp('R2', 10), comp('J1', 20, { locked: true })] };
  setProject(p);
  setMode('board');
  shell.refresh();
}
const xs = () => state.project.board.components.map((c) => c.x);
const button = (text) => $('proposal').querySelectorAll('button').find((b) => b.textContent.startsWith(text));

test('the sample adds a menu entry, a tool, a panel, an overlay and a command by itself', () => {
  open();
  assert.ok(shell.menuItems('tools').some((x) => x.label === 'Count to 50 million'));
  assert.ok(shell.entries('tools').some((t) => t.id === 'sample-mark'));
  assert.ok(shell.entries('overlays').some((o) => o.id === 'sample'));
  shell.paletteEntries().find((x) => x.title.startsWith('Sample: show')).run();
  assert.equal($('sample').textContent, 'Test3 components on the board');
});

test('a proposal: look, take a part of it, undo it', { skip }, async () => {
  open();
  const decided = shell.menuItems('tools').find((x) => x.label?.startsWith('Propose')).action();
  await new Promise((r) => setTimeout(r, 20));
  assert.equal($('right-tabs').querySelector('.active').textContent, 'Proposal');
  const boxes = $('proposal').querySelectorAll('input');
  assert.equal(boxes.length, 2, 'the locked connector is not in it');
  assert.deepEqual(xs(), [5, 10, 20], 'nothing changes before the user says so');
  boxes[1].checked = false;
  boxes[1].dispatch('change');
  button('Accept 1 of 2').click();
  await decided;
  assert.deepEqual(xs(), [7, 10, 20]);
  assert.equal($('proposal'), null);
  undo();
  assert.deepEqual(xs(), [5, 10, 20]);
});

test('what was changed meanwhile is kept, and rejecting changes nothing', { skip }, async () => {
  open();
  const base = structuredClone(state.project), after = structuredClone(base);
  for (const c of after.board.components) c.x += 2;
  const proposal = call('proposal.between', { title: 'Move', summary: '', before: base, after });
  let decision = showProposal(proposal, { base });
  button('Reject').click();
  assert.equal(await decision, 'rejected');
  assert.deepEqual(xs(), [5, 10, 20]);

  decision = showProposal(proposal, { base });
  mutate((p) => { p.board.components[0].x = 30; });
  button('Accept all').click();
  assert.equal(await decision, 'accepted');
  assert.deepEqual(xs(), [30, 12, 22]);

  decision = showProposal(proposal, { base });
  setProject(blankProject());
  assert.equal(await decision, 'rejected', 'another project closes it');
});

test('item keys lead to the item and to its place', () => {
  open();
  const p = state.project;
  p.sheets[0].wires.push({ id: 'w1', x1: 1, y1: 2, x2: 9, y2: 2 });
  assert.deepEqual(itemAt(p, 'c:R2'), { x: 10, y: 5 });
  assert.deepEqual(itemAt(p, 'outline'), { x: 20, y: 10 });
  assert.deepEqual(itemAt(p, 's:s1/w1'), { x: 1, y: 2, sheet: 's1' });
  assert.equal(itemOf(p, 'c:R9'), null);
  assert.equal(itemOf(p, 'name'), null);
  assert.deepEqual(['c:R1', 'outline', 's:s1/w1', 'name'].map(isBoardItem), [true, true, false, false]);
});
