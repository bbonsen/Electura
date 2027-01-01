// Where the things that a page explains are in the window: the button of a tool, the entry of a menu, and
// the key. For the help in the app and for the one on the internet (scripts/help-pages.mjs).

import { entryId } from '../../shell.js';
import { everywhere, keysIn } from './keys.js';

const MENUS = { file: 'File', tools: 'Tools', help: 'Help' };
const GROUPS = { import: 'Import', export: 'Export' };

/** The menu entry or tool behind a topic, as registered now. */
function entryOf(topic) {
  const [kind, mode, id] = topic.split('/');
  if (kind === 'menu') return everywhere('menu').find((m) => `menu/${entryId(m)}` === topic);
  if (kind === 'tool') return everywhere('tools').find((t) => t.id === id && (t.mode || mode) === mode);
  return null;
}

/** What a menu entry or tool is called, for the search; '' for a topic that is neither. */
export function nameOf(topic) {
  const x = entryOf(topic);
  return x ? (x.label || x.tip).replace(/\s+·\s+F\d+$/, '') : '';
}

/** [{ text, icon, keys }] for the topics of a section. `icon` only for a tool; `label` writes a key. */
export const placesOf = (topics, label) => topics.map((t) => [t, entryOf(t)]).filter(([, x]) => x).map(([t, x]) => ({
  text: x.menu ? [MENUS[x.menu], GROUPS[x.group], x.label].filter(Boolean).join(' ▸ ') : nameOf(t),
  icon: x.menu ? null : x.icon,
  keys: x.key ? keysIn(x.key, label) : [],
}));
