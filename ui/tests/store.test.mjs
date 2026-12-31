// The project as the interface keeps and saves it.
import test from 'node:test';
import assert from 'node:assert/strict';
import { installPage } from './dom.mjs';

installPage();
const { setProject, blankProject, serialize, uid } = await import('../src/store.js');

const board = (footprint, id) => ({ outline: [], components: [{ ref: 'R1', footprint }], tracks: [{ id, net: 'A', pts: [] }] });

test('further layouts and configurations are saved, with the footprints they use', () => {
  const project = {
    ...blankProject(),
    footprints: { 'x:A': { id: 'x:A' }, 'x:B': { id: 'x:B' }, 'x:C': { id: 'x:C' } },
    board: board('x:A', 't1'),
    layouts: [{ id: 'l1', board: { ...board('x:B', 't70'), name: 'Small', omitted: ['/|p1'] } }],
    configurations: [{ id: 'g80', name: 'Lite', layout: 'l1', fitted: { '/|p1': false } }],
  };
  setProject(structuredClone(project));
  const saved = JSON.parse(serialize());
  assert.deepEqual(saved.layouts, project.layouts);
  assert.deepEqual(saved.configurations, project.configurations);
  assert.deepEqual(Object.keys(saved.footprints), ['x:A', 'x:B'], 'what no layout uses goes');
  assert.ok(Number(uid('t').slice(1)) > 80, 'new ids stay clear of theirs');
});

const three = () => ({
  ...blankProject(),
  board: { ...board('x:A', 't1'), name: 'Large', outline: [[0, 0], [9, 0], [9, 9]] },
  layouts: [{ id: 'l1', board: { ...board('x:B', 't70'), name: 'Small' } }, { id: 'l2', board: { ...board('x:C', 't71'), name: 'Round' } }],
  configurations: [
    { fitted: {}, id: 'c1', name: 'Standard' }, { fitted: {}, id: 'c2', layout: 'l1', name: 'Small' },
    { fitted: { '/|p1': false }, id: 'c3', layout: 'l1', name: 'Lite' }, { fitted: {}, id: 'c4', layout: 'l2', name: 'Round' },
  ],
  footprints: { 'x:A': { id: 'x:A' }, 'x:B': { id: 'x:B' }, 'x:C': { id: 'x:C' } },
});
const { state, on, mutate, undo, redo, canUndo, showConfiguration, showLayout, layoutInView, wholeProject, replaceWhole, replaceProject } = await import('../src/store.js');

test('the layout of the configuration in view is the board, and the file does not notice', () => {
  setProject(three());
  const saved = serialize();
  assert.equal(state.config, 'c1');
  const heard = [];
  on('config', (e) => heard.push(e.layout));
  const names = [];
  for (const id of ['c2', 'c3', 'c4', 'c1', 'c4', 'c2']) {
    assert.ok(showConfiguration(id));
    names.push(state.project.board.name);
    assert.equal(serialize(), saved, `the file is the same, letter for letter, with ${id} in view`);
  }
  assert.deepEqual(names, ['Small', 'Small', 'Round', 'Large', 'Round', 'Small']);
  assert.deepEqual(heard, [true, false, true, true, true, true], 'says whether the board is another one');
  assert.equal(canUndo(), false, 'looking changes nothing');
  assert.equal(state.dirty, false);
});

test('work on a layout lands in that layout, and undo goes back to where it was done', () => {
  setProject(three());
  const saved = serialize();
  showConfiguration('c2');
  mutate((p) => { p.board.components[0].x = 5; });
  assert.equal(wholeProject().layouts[0].board.components[0].x, 5);
  assert.equal(wholeProject().board.components[0].x, undefined);
  showConfiguration('c1');
  undo();
  assert.equal(state.config, 'c2');
  assert.equal(serialize(), saved);
  showConfiguration('c4');
  redo();
  assert.deepEqual([state.config, state.project.board.components[0].x], ['c2', 5]);
});

test('a project that comes back from the core keeps its layout in view', () => {
  setProject(three());
  showConfiguration('c4');
  const next = structuredClone(state.project);
  delete next.inView; // the core does not know it
  next.board.components[0].x = 7;
  replaceProject(next);
  assert.equal(state.config, 'c4');
  assert.deepEqual([wholeProject().board.name, wholeProject().layouts[1].board.components[0].x], ['Large', 7]);
});

test('a configuration that goes makes room for another, and its layout can be missing', () => {
  setProject(three());
  showConfiguration('c4');
  const next = wholeProject();
  next.configurations = next.configurations.filter((c) => c.id !== 'c4');
  replaceWhole(next);
  assert.deepEqual([state.config, layoutInView()], ['c1', '']);
  undo();
  assert.deepEqual([state.config, layoutInView()], ['c4', 'l2']);

  const lost = three();
  lost.configurations[0].layout = 'gone';
  setProject(lost);
  assert.equal(state.config, 'c2', 'the first that can be shown');
  assert.equal(showConfiguration('c1'), false);
  assert.equal(state.config, 'c2');
  assert.equal(showLayout('l2'), true);
  assert.equal(state.config, 'c4');
});

test('further layouts without a first board', () => {
  const p = three();
  delete p.board;
  setProject(p);
  const saved = serialize();
  assert.equal(state.project.board, undefined);
  showConfiguration('c2');
  assert.equal(state.project.board.name, 'Small');
  assert.equal(serialize(), saved);
  showConfiguration('c4');
  showConfiguration('c1');
  assert.equal(state.project.board, undefined);
  assert.equal(serialize(), saved);
});

test('an id of a part that is gone is not given out again', () => {
  const p = three();
  p.configurations[2].fitted = { '/b2|p900': false };
  setProject(p);
  assert.ok(Number(uid('p').slice(1)) > 900);
});
