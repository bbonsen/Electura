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
