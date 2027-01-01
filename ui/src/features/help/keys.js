// The list of keys, made from what has been registered with the shell. Nothing is written down here,
// so the list has every key there is and no other.

import { entries } from '../../shell.js';
import { keyLabel } from '../../ui.js';

const KINDS = ['shortcuts', 'menu', 'commands', 'tools', 'keys'];
const NAMES = { ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓', PageUp: 'Page Up', PageDown: 'Page Down' };

/** Every entry of a kind, in both editors. */
export const everywhere = (kind) => [...new Set([...entries(kind, 'schematic'), ...entries(kind, 'board')])];

/** The keys named in one text: 'R / Shift+R' -> ['R', 'Shift+R'], as this computer writes them or as in the files. */
export const keysIn = (key, label = keyLabel) => key.split(' / ').map((k) => label(k).replace(/(Arrow|Page)\w+/, (n) => NAMES[n]));

/** [{ title, rows: [{ key, title }] }]: what works in both editors, in each, and then what belongs to a mode of its own. */
export function keyGroups() {
  const groups = new Map([['Everywhere', []], ['On the schematic', []], ['On the board', []]]);
  for (const kind of KINDS) {
    for (const x of everywhere(kind)) {
      if (!x.key) continue;
      const name = x.group && kind === 'keys' ? x.group : { schematic: 'On the schematic', board: 'On the board' }[x.mode] || 'Everywhere';
      if (!groups.has(name)) groups.set(name, []);
      groups.get(name).push({ key: x.key, title: (x.title || x.label || x.tip).replace(/…$/, '').replace(/\s+·\s+F\d+$/, '') });
    }
  }
  // Ctrl+O is a menu entry and is also read by the drawing: once is enough.
  return [...groups].map(([title, rows]) => ({ title, rows: rows.filter((r, i) => rows.findIndex((o) => o.key === r.key) === i) })).filter((g) => g.rows.length);
}

/** The same as Markdown, for the page on GitHub. */
export const keysAsText = () => keyGroups().map((g) => [`### ${g.title}`, '', '| Key | Does |', '|---|---|',
  ...g.rows.map((r) => `| ${keysIn(r.key, (k) => k).map((k) => `\`${k}\``).join(' ')} | ${r.title} |`), ''].join('\n')).join('\n');
