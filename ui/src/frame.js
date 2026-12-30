// Drawing waits for the next frame, so that many changes in a row paint once.

/** How long a frame may stay away, in ms, before the work is done without it. */
const LATE = 250;

/**
 * Run `fn` before the next repaint. Returns a function that calls it off. A covered or minimised
 * window gets no frames (macOS stops them), which would leave the old drawing in place until it is
 * uncovered; then a timer does the work.
 */
export function nextFrame(fn) {
  const cancel = () => {
    cancelAnimationFrame(frame);
    clearTimeout(timer);
  };
  const run = () => {
    cancel();
    fn();
  };
  const frame = requestAnimationFrame(run);
  const timer = setTimeout(run, LATE);
  return cancel;
}
