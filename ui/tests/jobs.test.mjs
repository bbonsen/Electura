// Running jobs: the loop both the worker and the page use, with a stand-in and with the real core.
import test from 'node:test';
import assert from 'node:assert/strict';
import { driveJob, nextTurn } from '../src/job-loop.js';
import { call } from '../src/core.js';
import { loadCore, skip } from './wasm.mjs';

const run = (core, cmd, args, { stopAfter = Infinity, keep, budgetMs } = {}) => {
  const seen = [];
  return driveJob(core, cmd, args, {
    report: (p) => seen.push(p), stopped: () => (seen.length >= stopAfter ? { keep } : null), pause: nextTurn, budgetMs,
  }).then((end) => ({ ...end, seen }));
};

test('a job is started, stepped until done and its result handed over', async () => {
  const log = [];
  let left = 3;
  const core = (cmd, args) => {
    log.push([cmd, args]);
    if (cmd === 'job.start') return { job: 7 };
    return --left ? { done: false, progress: 1 - left / 3, message: 'busy' } : { done: true, progress: 1, message: 'done', result: 42 };
  };
  const end = await run(core, 'x.run', { a: 1 }, { budgetMs: 9 });
  assert.deepEqual([end.result, end.stopped, end.seen.length], [42, false, 3]);
  assert.deepEqual(log[0], ['job.start', { cmd: 'x.run', args: { a: 1 } }]);
  assert.deepEqual(log[1], ['job.step', { job: 7, budgetMs: 9 }]);
  assert.ok(end.seen.every((p) => !('result' in p)));
});

test('an error in a step ends the job with that error', async () => {
  const core = (cmd) => { if (cmd === 'job.start') return { job: 1 }; throw new Error('no board'); };
  await assert.rejects(run(core, 'x', {}), /no board/);
});

test('the core counts, in steps, and stops when asked', { skip }, async () => {
  await loadCore();
  const all = await run(call, 'job.count', { to: 3_000_000 }, { budgetMs: 1 });
  assert.deepEqual([all.result, all.stopped], [{ counted: 3_000_000 }, false]);
  assert.ok(all.seen.length > 1, 'the clock the page gives the core splits the work');
  assert.ok(all.seen.every((p, i) => !i || p.progress >= all.seen[i - 1].progress));
  const kept = await run(call, 'job.count', { to: 1e12 }, { stopAfter: 2, keep: true, budgetMs: 1 });
  assert.ok(kept.stopped && kept.result.counted > 0 && kept.result.counted < 1e12);
  const dropped = await run(call, 'job.count', { to: 1e12 }, { stopAfter: 1, keep: false, budgetMs: 1 });
  assert.deepEqual([dropped.stopped, dropped.result], [true, null]);
  await assert.rejects(run(call, 'job.nothing', {}), /unknown job/);
});
