// Runs one job of the core from start to end, in the web worker or on the page.

/**
 * `call` is the core. Between steps it reports the progress, then waits for `pause()` so that a
 * request to stop can come in: `stopped()` returns null, or { keep } once someone wants to stop.
 * Resolves to { result, stopped }; the result is null when a stopped job was not to be kept.
 */
export async function driveJob(call, cmd, args, { report, stopped, pause, budgetMs = 50 }) {
  const { job } = call('job.start', { cmd, args });
  for (;;) {
    const stop = stopped();
    if (stop) return { result: call('job.cancel', { job, keep: !!stop.keep }).result, stopped: true };
    const { result = null, ...progress } = call('job.step', { job, budgetMs });
    report(progress);
    if (progress.done) return { result, stopped: false };
    await pause();
  }
}

/** Lets waiting messages and events through. */
export const nextTurn = () => new Promise((resolve) => setTimeout(resolve));
