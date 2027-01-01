// The tool that draws lines, rectangles and text boxes on a sheet. How drawings are shown, moved and
// changed is in drawings.js, editor.js and panels/drawing.js.

import { register } from '../../shell.js';
import { state, on, emit, mutate, select, setTool, uid } from '../../store.js';
import { snap } from '../../geom.js';
import { drawDrawings, SIZE } from '../../drawings.js';
import { focusField } from '../../panels/inspector.js';
import { h } from '../../ui.js';

const KINDS = [['line', 'Line'], ['rect', 'Rectangle'], ['box', 'Text box']];
/** Smaller than this is a click and no frame. */
const SMALL = 10;
/** What a click without a drag makes of a text box. */
const BOX = { w: 120, h: 40 };

const kind = () => state.toolOpts.kind || 'line';
/** What is being drawn: { pts } of a line, or { x0, y0 } of a frame; and where the pointer is. */
let draft = null, at = null;

const words = () => ({ text: '', size: SIZE });
function frame() {
  const [x, y] = [Math.min(draft.x0, at[0]), Math.min(draft.y0, at[1])];
  return { t: kind(), x, y, w: Math.abs(at[0] - draft.x0), h: Math.abs(at[1] - draft.y0), ...(kind() === 'box' ? { words: words() } : {}) };
}

/** With Shift a line keeps to the eight directions of a compass. */
function aim({ gx, gy, event }) {
  if (!draft?.pts || !event.shiftKey) return [gx, gy];
  const [x, y] = draft.pts.at(-1), dx = gx - x, dy = gy - y, far = Math.max(Math.abs(dx), Math.abs(dy));
  const straight = Math.min(Math.abs(dx), Math.abs(dy)) < far * 0.41;
  if (!straight) return [x + Math.sign(dx) * snap(far), y + Math.sign(dy) * snap(far)];
  return Math.abs(dx) > Math.abs(dy) ? [gx, y] : [x, gy];
}

function add(shape) {
  let id = null;
  mutate((_, sheet) => { id = uid('d'); sheet.drawings.push({ id, ...shape }); });
  return id;
}

/** End a line with the points it has. */
function endLine() {
  const pts = draft?.pts;
  draft = null;
  if (!pts || pts.length < 2) return;
  const [a, b] = [pts[0], pts.at(-1)];
  const closed = pts.length > 3 && a[0] === b[0] && a[1] === b[1];
  add(closed ? { t: 'line', pts: pts.slice(0, -1), closed: true } : { t: 'line', pts });
}

function pointer(what, p) {
  at = aim(p);
  if (kind() === 'line') {
    if (what !== 'down') return;
    draft ||= { pts: [] };
    const last = draft.pts.at(-1);
    const same = last && last[0] === at[0] && last[1] === at[1];
    if (!same) draft.pts.push(at);
    const [first] = draft.pts;
    // A double click ends it, and so does coming back to where it began.
    if ((same && draft.pts.length > 1) || (draft.pts.length > 3 && first[0] === at[0] && first[1] === at[1])) endLine();
    return;
  }
  if (what === 'down') draft = { x0: at[0], y0: at[1] };
  if (what !== 'up' || !draft) return;
  const shape = frame();
  draft = null;
  if (shape.w < SMALL || shape.h < SMALL) {
    if (shape.t !== 'box') return emit('draw');
    Object.assign(shape, BOX);
  }
  const id = add(shape);
  if (shape.t !== 'box') return;
  setTool('select');
  select([id]);
  focusField('words');
}

function press(e) {
  if (!draft) return false;
  if (e.key === 'Escape') draft = null;
  else if (e.key === 'Enter' && draft.pts) endLine();
  else if (e.key === 'Backspace' && draft.pts?.length > 1) draft.pts.pop();
  else return false;
  return true;
}

function options(bar) {
  bar.append(h('div', { class: 'seg' }, KINDS.map(([value, text]) => h('button', {
    class: value === kind() ? 'active' : '', onclick: () => { endLine(); state.toolOpts.kind = value; emit('tool'); },
  }, text))));
}

// Taking another tool ends the line that is being drawn; another sheet or project drops it.
on('tool', () => { if (state.tool !== 'draw') endLine(); });
for (const event of ['nav', 'mode']) on(event, () => { draft = null; });

register({
  id: 'drawings',
  tools: [{
    id: 'draw', mode: 'schematic', group: 'add', icon: 'M4 20l4-1L19 8l-3-3L5 16z M14 7l3 3', tip: 'Line, rectangle or text box', key: 'D', pointer, press, options,
    hint: 'Line: click from corner to corner, Enter or a double click ends · Rectangle, text box: drag · Shift keeps a line straight',
  }],
  overlays: [{
    id: 'drawings', mode: 'schematic', when: () => !!draft && !!at && state.tool === 'draw',
    draw: (ctx, { px, colors }) => drawDrawings(ctx, [draft.pts ? { t: 'line', pts: [...draft.pts, at] } : frame()], { px }, () => colors.select),
  }],
});
