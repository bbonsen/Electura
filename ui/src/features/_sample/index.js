// An example of a feature: a menu entry, a command, a tool, a panel, an overlay, a job and a
// proposal, without a change to any other file. Copy the folder to start a new one.
//
// Folders whose name starts with '_' are not part of the app; this one is loaded with
// ?feature=_sample in the address of the browser build.

import { register, style, showPanel } from '../../shell.js';
import { state } from '../../store.js';
import { call } from '../../core.js';
import { h, toast } from '../../ui.js';

style(new URL('./sample.css', import.meta.url));

/** Points the sample tool has marked on the board. */
const marks = [];

async function count() {
  const { runJob } = await import('../../jobs.js');
  const { result, stopped } = await runJob('job.count', { to: 50_000_000 }, { title: 'Counting', keep: true });
  toast(`${stopped ? 'Stopped' : 'Done'}: counted to ${result.counted.toLocaleString('en')}.`);
  return result;
}

/** Propose to move every component that is not locked 2 mm to the right. */
async function nudge() {
  const { showProposal } = await import('../../proposal/index.js');
  const before = state.project;
  if (!before.board) return toast('There is no board yet.');
  const after = structuredClone(before);
  for (const c of after.board.components) if (!c.locked) c.x += 2;
  const proposal = call('proposal.between', { title: 'Move components', summary: 'Every component that is not locked goes 2 mm to the right.', before, after });
  return showProposal(proposal, { base: before });
}

register({
  id: '_sample',
  menu: [
    { menu: 'tools', group: 'Sample', label: 'Count to 50 million', action: count },
    { menu: 'tools', group: 'Sample', label: 'Propose to move the components', mode: 'board', action: nudge },
  ],
  commands: [{ id: 'sample', title: 'Sample: show the panel', key: 'Alt+S', mode: 'board', run: () => showPanel('sample') }],
  tools: [{
    id: 'sample-mark', mode: 'board', group: 'sample', icon: 'M12 4v16 M4 12h16', tip: 'Sample: mark a point', key: 'M', hint: 'Click to mark a point',
    pointer: (kind, at) => { if (kind === 'down') marks.push([at.gx, at.gy]); },
  }],
  panels: [{
    id: 'sample', side: 'right', mode: 'board', title: 'Sample', order: 2, on: ['change'],
    draw: (el) => el.replaceChildren(h('strong', {}, state.project?.name), h('div', {}, `${state.project?.board?.components.length || 0} components on the board`)),
  }],
  overlays: [{
    id: 'sample', mode: 'board', title: 'Sample marks',
    draw: (ctx, { px, colors }) => {
      ctx.strokeStyle = colors.highlight;
      ctx.lineWidth = 2 * px;
      for (const [x, y] of marks) ctx.strokeRect(x - 6 * px, y - 6 * px, 12 * px, 12 * px);
    },
  }],
});
