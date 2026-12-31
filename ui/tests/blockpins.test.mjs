// Dragging the pins of a sub-sheet block: where they may go, and what the wires do meanwhile.
import test from 'node:test';
import assert from 'node:assert/strict';
import { pinAt, placesFor, grabPin, dragPin } from '../src/blockpins.js';
import { blockPinPoint } from '../src/geom.js';

const wires = (list) => list.map(([x1, y1, x2, y2], i) => ({ id: `w${i}`, x1, y1, x2, y2 }));
/** A sheet with a block at (100, 100), 60 x 60, with its pins as [name, side, pos], and wires. */
const sheet = (pins, list = [], labels = []) => ({
  blocks: [{ id: 'b', x: 100, y: 100, w: 60, h: 60, pins: pins.map(([name, side, pos]) => ({ name, side, pos })) }],
  wires: wires(list), labels: labels.map(([x, y], i) => ({ id: `l${i}`, x, y, text: 'N' })), flags: [],
});
const points = (s, pins = []) => [
  ...s.blocks.flatMap((b) => b.pins.map((p) => { const [x, y] = blockPinPoint(b, p); return { x, y, kind: 'pin' }; })),
  ...pins.map(([x, y]) => ({ x, y, kind: 'pin' })), ...s.labels.map((l) => ({ x: l.x, y: l.y, kind: 'label' })),
];
const grab = (s, name = 'A', pins = []) => grabPin(s, s.blocks[0], s.blocks[0].pins.find((p) => p.name === name), points(s, pins));
/** The wires without their ids and direction, in a fixed order. */
const lines = (s) => s.wires.map((w) => [[w.x1, w.y1], [w.x2, w.y2]].sort((a, b) => a[0] - b[0] || a[1] - b[1]).flat().join(' ')).sort();

test('a pin is taken hold of just inside the edge', () => {
  const s = sheet([['A', 'left', 10], ['B', 'top', 30]]);
  assert.equal(pinAt(s, 103, 111)?.pin.name, 'A');
  assert.equal(pinAt(s, 131, 103)?.pin.name, 'B');
  assert.equal(pinAt(s, 97, 110), null, 'outside is the wire');
  assert.equal(pinAt(s, 115, 110), null, 'further in is the block');
  assert.equal(pinAt(s, 103, 118), null);
});

test('it stays on its side, clear of the corners and of the other pins', () => {
  const s = sheet([['A', 'left', 10], ['B', 'left', 30], ['C', 'right', 20]]);
  const [b] = s.blocks;
  assert.deepEqual([placesFor(b, b.pins[0], 0, 121)[0], placesFor(b, b.pins[0], 0, 0)[0], placesFor(b, b.pins[0], 0, 900)[0]], [20, 10, 50]);
  assert.ok(!placesFor(b, b.pins[0], 0, 130).includes(30));
  assert.equal(placesFor(b, b.pins[0], 0, 124, 5)[0], 25);
});

test('labels and flags on the pin come along, and going back leaves everything as it was', () => {
  const s = sheet([['A', 'left', 10]], [[100, 110, 60, 110]], [[100, 110]]);
  const before = structuredClone(s);
  const g = grab(s);
  assert.equal(dragPin(g, 40), true);
  assert.deepEqual([s.labels[0].x, s.labels[0].y, s.blocks[0].pins[0].pos], [100, 140, 40]);
  assert.equal(dragPin(g, 10), true);
  assert.deepEqual(s, before);
});

test('a loose wire gets one corner, and one to a pin enters it straight', () => {
  const loose = sheet([['A', 'left', 10]], [[60, 110, 100, 110]]);
  assert.ok(dragPin(grab(loose), 40));
  assert.deepEqual(lines(loose), ['60 110 60 140', '60 140 100 140']);
  const pinned = sheet([['A', 'left', 10]], [[60, 110, 100, 110]]);
  assert.ok(dragPin(grab(pinned, 'A', [[60, 110]]), 40));
  assert.deepEqual(lines(pinned), ['60 110 80 110', '80 110 80 140', '80 140 100 140']);
  assert.equal(new Set(pinned.wires.map((w) => w.id)).size, 3);
});

test('a corner slides along with the pin', () => {
  const s = sheet([['A', 'left', 10]], [[100, 110, 60, 110], [60, 110, 60, 200]]);
  const g = grab(s);
  assert.ok(dragPin(g, 40));
  assert.deepEqual(lines(s), ['60 140 100 140', '60 140 60 200']);
  assert.deepEqual(s.wires.map((w) => w.id).sort(), ['w0', 'w1']);
  // Not when something else is connected there.
  const t = sheet([['A', 'left', 10]], [[100, 110, 60, 110], [60, 110, 60, 200], [20, 110, 60, 110]]);
  assert.ok(dragPin(grab(t), 40));
  assert.ok(lines(t).includes('20 110 60 110') && lines(t).includes('60 110 60 200'), 'the others stay');
  assert.ok(lines(t).includes('60 140 100 140'));
});

test('a wire does not run through the end of another one', () => {
  // The way straight down at x = 60 is where the wire of B ends.
  const s = sheet([['A', 'left', 10], ['B', 'left', 20]], [[60, 110, 100, 110], [60, 120, 100, 120]]);
  assert.ok(dragPin(grab(s), 40));
  assert.ok(lines(s).includes('60 120 100 120'));
  assert.deepEqual(lines(s).filter((l) => l !== '60 120 100 120'), ['60 110 80 110', '80 110 80 140', '80 140 100 140']);
});

test('what is connected along the wire stays connected', () => {
  const s = sheet([['A', 'left', 10]], [[20, 110, 100, 110]], [[60, 110]]);
  assert.ok(dragPin(grab(s), 40));
  assert.ok(lines(s).some((l) => l.startsWith('20 110 ') && +l.split(' ')[2] >= 60), 'the label is still on it');
});

test('the pin does not go where the wiring would change', () => {
  // Another wire ends right where the pin would come.
  const s = sheet([['A', 'left', 10]], [[60, 110, 100, 110], [60, 140, 100, 140]]);
  const before = structuredClone(s);
  const g = grab(s);
  assert.equal(dragPin(g, 40), false);
  assert.deepEqual(s, before);
  assert.equal(dragPin(g, 30), true);
});

test('a part right on the pin holds it', () => {
  const s = sheet([['A', 'left', 10], ['B', 'left', 30]]);
  assert.equal(dragPin(grab(s, 'A', [[100, 110]]), 50), false);
  assert.equal(dragPin(grab(s, 'B', [[100, 110]]), 50), true);
});

test('the top edge works like the left one, and a bus stays a bus', () => {
  const s = sheet([['A', 'top', 10]], [[110, 60, 110, 100]]);
  s.wires[0].bus = true;
  assert.ok(dragPin(grab(s), 40));
  assert.deepEqual(lines(s), ['110 60 140 60', '140 60 140 100']);
  assert.ok(s.wires.every((w) => w.bus));
});
