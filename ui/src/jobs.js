// Long work: placement, routing, analysis. Runs in a web worker, shows how far it is, can be
// stopped, and leaves the window usable meanwhile.

import { call } from './core.js';
import { driveJob, nextTurn } from './job-loop.js';
import { h } from './ui.js';

/**
 * Run a job without showing anything. Returns { done, stop(keep) }: `done` resolves to
 * { result, stopped }, with `result` null when the job was stopped and nothing kept.
 */
export function startJob(cmd, args, onProgress = () => {}) {
  let worker = null;
  let stopping = null;
  const onPage = () => driveJob(call, cmd, args, { report: onProgress, stopped: () => stopping, pause: nextTurn, budgetMs: 12 });
  const done = new Promise((resolve, reject) => {
    // Where a worker cannot start, the job runs on the page in small steps.
    const fallBack = (why) => {
      console.warn('Jobs run on the page:', why);
      worker?.terminate();
      worker = null;
      onPage().then(resolve, reject);
    };
    let ready = false;
    try {
      worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
    } catch (err) {
      return fallBack(err);
    }
    worker.onmessage = ({ data }) => {
      if (data.ready) ready = true;
      else if (data.progress) onProgress(data.progress);
      else if (data.end) resolve(data.end);
      else if (ready) reject(new Error(data.error));
      else fallBack(data.error);
    };
    worker.onerror = (e) => {
      e.preventDefault?.();
      if (ready) reject(new Error(e.message || 'The job stopped unexpectedly.')); else fallBack(e.message);
    };
    worker.postMessage({ cmd, args });
  }).finally(() => worker?.terminate());
  return { done, stop(keep = false) { stopping = { keep }; worker?.postMessage({ stop: stopping }); } };
}

/**
 * Run a job with a progress bar and a Stop button over the drawing. `keep`: stopping returns the
 * best result so far instead of nothing. Resolves like `startJob().done`.
 */
export async function runJob(cmd, args, { title, keep = false, onProgress } = {}) {
  const text = h('span', { class: 'muted' }, 'Starting…');
  const bar = h('progress', { max: 1, value: 0, 'aria-label': title });
  const stop = h('button', { class: 'outline small', title: keep ? 'Stop and keep what is done so far' : 'Stop', onclick: () => { stop.disabled = true; job.stop(keep); } }, 'Stop');
  const card = h('div', { class: 'job', role: 'status' }, h('strong', {}, title), bar, text, stop);
  document.getElementById('jobs').append(card);
  const job = startJob(cmd, args, (p) => {
    bar.value = p.progress;
    text.textContent = p.message;
    onProgress?.(p);
  });
  try {
    return await job.done;
  } finally {
    card.remove();
  }
}
