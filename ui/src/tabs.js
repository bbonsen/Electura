// The row of open projects under the top bar.

import { register } from './shell.js';
import { on, tabs, currentTab, showTab, inGesture } from './store.js';
import { h, icon } from './ui.js';

/** Whether a mouse button is down: what is being dragged belongs to the project in front. */
let pressed = false;

function step(by) {
  if (pressed || inGesture()) return;
  const all = tabs();
  showTab(all[(all.indexOf(currentTab()) + by + all.length) % all.length]);
}

/** `close(tab)` asks before it closes one with changes; `create()` opens an empty project. */
export function initTabs({ close, create }) {
  const row = h('div', { class: 'row', role: 'tablist', 'aria-label': 'Open projects' });
  document.getElementById('tabs').append(row, h('button', { class: 'icon small', title: 'New project', 'aria-label': 'New project', onclick: create }, icon('plus')));

  const draw = () => {
    row.replaceChildren(...tabs().map((t) => {
      const front = t === currentTab();
      const name = t.project.name || 'Untitled';
      return h('div', { class: 'tab' + (front ? ' active' : ''), title: t.file?.path || name, onauxclick: (e) => { if (e.button === 1) void close(t); } },
        h('button', { class: 'name', role: 'tab', 'aria-selected': String(front), onclick: () => showTab(t) },
          t.dirty ? h('span', { class: 'dot', title: 'Not saved to a file yet' }) : null, h('span', {}, name)),
        h('button', { class: 'close', title: 'Close', 'aria-label': `Close ${name}`, onclick: () => void close(t) }, icon('close')));
    }));
    row.querySelector('.active')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  };
  for (const evt of ['tabs', 'change']) on(evt, draw);
  window.addEventListener('pointerdown', () => { pressed = true; }, true);
  for (const evt of ['pointerup', 'pointercancel', 'blur']) window.addEventListener(evt, () => { pressed = false; }, true);

  const several = () => tabs().length > 1;
  register({
    id: 'tabs',
    commands: [
      { id: 'next-project', title: 'Next open project', key: 'Ctrl+Tab', when: several, run: () => step(1) },
      { id: 'previous-project', title: 'Previous open project', key: 'Ctrl+Shift+Tab', when: several, run: () => step(-1) },
    ],
  });
}
