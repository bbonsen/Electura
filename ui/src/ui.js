// Small DOM helpers shared by the panels: element builder, icons, menus, toasts.

/** h('div', { class: 'row', onclick }, child, 'text') */
export function h(tag, attrs = {}, ...children) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v === false || v == null) continue;
    if (k === 'class') el.className = v;
    else if (k === 'dataset') Object.assign(el.dataset, v);
    else if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k in el && k !== 'list') el[k] = v;
    else el.setAttribute(k, v === true ? '' : v);
  }
  for (const c of children.flat()) {
    if (c == null || c === false) continue;
    el.append(c.nodeType ? c : document.createTextNode(String(c)));
  }
  return el;
}

const ICONS = {
  select: 'M5 3l14 7-6 2-2 6z',
  wire: 'M3 17h6V7h6M15 7h6',
  bus: 'M3 16h7V8h11 M3 19h10V11h8',
  label: 'M3 12l4-5h14v10H7z',
  port: 'M3 7h11l5 5-5 5H3z',
  power: 'M12 21v-9 M5 12h14 M8 8h8 M10.5 4h3',
  part: 'M8 5h8v14H8z M4 9h4 M4 15h4 M16 9h4 M16 15h4',
  block: 'M4 5h16v14H4z M4 10h3 M17 14h3',
  flag: 'M6 6l12 12 M18 6L6 18',
  text: 'M5 6h14 M12 6v13',
  undo: 'M9 7L4 12l5 5 M4 12h10a5 5 0 0 1 0 10h-2',
  redo: 'M15 7l5 5-5 5 M20 12H10a5 5 0 0 0 0 10h2',
  plus: 'M12 5v14 M5 12h14',
  close: 'M7 7l10 10 M17 7L7 17',
  schematic: 'M2 12h4l1.500-4 3 8 3-8 3 8 1.500-4h4',
  board: 'M4 4h16v16H4z M8 8h5v5H8z M13 10.500h3.500V16 M8 16.500h4',
  number: 'M10 4L7 20 M17 4l-3 16 M5 9h15 M4 15h15',
  file: 'M6 3h8l4 4v14H6z M14 3v4h4',
  theme: 'M12 3a9 9 0 1 0 9 9 7 7 0 0 1-9-9z',
  fit: 'M4 9V4h5 M20 9V4h-5 M4 15v5h5 M20 15v5h-5',
  chevron: 'M6 15l6-6 6 6',
  sheet: 'M5 4h14v16H5z M9 9h6 M9 13h6',
  trash: 'M5 7h14 M9 7V4h6v3 M7 7l1 13h8l1-13',
  rotate: 'M20 12a8 8 0 1 1-3-6.2 M20 4v5h-5',
  flip: 'M12 3v18 M8 7l-5 5 5 5z M16 7l5 5-5 5z',
  up: 'M12 19V5 M6 11l6-6 6 6',
  down: 'M12 5v14 M6 13l6 6 6-6',
  enter: 'M9 6l6 6-6 6',
  search: 'M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14z M16 16l5 5',
  route: 'M4 19v-6l8-8h8 M4 19h0 M20 5h0',
  via: 'M12 5a7 7 0 1 0 0 14 7 7 0 0 0 0-14z M12 10a2 2 0 1 0 0 4 2 2 0 0 0 0-4z',
  outline: 'M4 6h12l4 4v8H4z',
  zone: 'M4 5h16v14H4z M4 11l6-6 M4 17l12-12 M9 19L20 8 M15 19l5-5',
  eye: 'M2 12s4-7 10-7 10 7 10 7-4 7-10 7S2 12 2 12z M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z',
  eyeOff: 'M3 3l18 18 M10.6 5.1A10.6 10.6 0 0 1 12 5c6 0 10 7 10 7a17 17 0 0 1-3.2 4 M6.5 6.6A16.800 16.800 0 0 0 2 12s4 7 10 7a9.700 9.700 0 0 0 4.200-1',
  lock: 'M6 11h12v9H6z M8.500 11V8a3.500 3.500 0 0 1 7 0v3',
  pad: 'M4 8h16v8H4z M8 12h0',
  hole: 'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z',
  polygon: 'M4 6l9-2 7 6-3 10-6-5-6 3z',
  line: 'M5 19L19 5',
  rect: 'M4 6h16v12H4z',
  circle: 'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16z',
  arc: 'M4 18A14 14 0 0 1 20 8',
  pin: 'M3 12h11 M14 6v12 M3 12a1.500 1.500 0 1 0 0 .1',
  help: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z M9.500 9.500a2.500 2.500 0 1 1 3.700 2.200c-.8.45-1.200.9-1.200 1.800 M12 16.600h.01',
  tools: 'M20 7a5 5 0 0 1-6.500 6.300L6.800 20 4 17.200l6.700-6.700A5 5 0 0 1 17 4l-3 3 3 3z',
  sync: 'M20 11a8 8 0 0 0-14.500-4.500L4 8 M4 4v4h4 M4 13a8 8 0 0 0 14.500 4.500L20 16 M20 20v-4h-4',
};

/** An icon by name, or drawn from an SVG path on a 24 x 24 grid. */
export function icon(name) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('fill', 'none');
  svg.setAttribute('stroke', 'currentColor');
  svg.setAttribute('stroke-width', '1.8');
  svg.setAttribute('stroke-linecap', 'round');
  svg.setAttribute('stroke-linejoin', 'round');
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  path.setAttribute('d', ICONS[name] || (/^M[\d\s-]/.test(name) ? name : ''));
  svg.append(path);
  return svg;
}

/** Fill every element that has data-icon with its icon. */
export function hydrateIcons(root = document) {
  for (const el of root.querySelectorAll('[data-icon]')) {
    if (!el.firstChild || el.firstChild.nodeName !== 'svg') el.prepend(icon(el.dataset.icon));
  }
}

/**
 * An open dialog covers everything outside it, so menus and messages move into the topmost one
 * while they show. The elements are kept here: a dialog that redraws itself may drop them.
 */
const floating = {};
function float(id) {
  const el = (floating[id] ||= document.getElementById(id));
  const open = document.activeElement?.closest?.('dialog[open]') || [...document.querySelectorAll('dialog[open]')].at(-1);
  (open || document.body).append(el);
  return el;
}

let toastTimer = 0;
export function toast(message, kind = '') {
  const el = float('toast');
  el.textContent = message;
  el.className = kind;
  el.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (el.hidden = true), kind === 'error' ? 6000 : 2600);
}

/** Report a failed action to the user instead of losing it in the console. */
export function fail(err) {
  console.error(err);
  toast(String(err?.message || err), 'error');
}

/**
 * Pop a menu next to an element. Items: { label, key, action, disabled } | { heading } |
 * { divider: true }.
 */
export function showMenu(anchor, items, side = 'below') {
  const menu = float('menu');
  menu.replaceChildren();
  for (const item of items) {
    if (item.divider) menu.append(h('div', { class: 'divider' }));
    else if (item.heading) menu.append(h('div', { class: 'heading' }, item.heading));
    else {
      menu.append(h('button', {
        disabled: !!item.disabled,
        onclick: () => { hideMenu(); item.action(); },
      }, item.label, item.key ? h('span', { class: 'key' }, keyLabel(item.key)) : null));
    }
  }
  menu.hidden = false;
  const r = anchor.getBoundingClientRect();
  const mw = menu.offsetWidth, mh = menu.offsetHeight;
  let x = side === 'right' ? r.right + 6 : r.left;
  let y = side === 'right' ? r.top : r.bottom + 4;
  x = Math.max(6, Math.min(x, window.innerWidth - mw - 6));
  y = Math.max(6, Math.min(y, window.innerHeight - mh - 6));
  menu.style.left = x + 'px';
  menu.style.top = y + 'px';
  setTimeout(() => window.addEventListener('pointerdown', outside, { capture: true, once: true }));
}
function outside(e) {
  const menu = floating.menu;
  if (menu.contains(e.target)) window.addEventListener('pointerdown', outside, { capture: true, once: true });
  else hideMenu();
}
export function hideMenu() {
  if (floating.menu) floating.menu.hidden = true;
}

const IS_MAC = /Mac|iPhone|iPad/.test(globalThis.navigator?.platform || globalThis.navigator?.userAgent || '');

/** A shortcut written as 'Ctrl+Shift+S', shown the way this platform writes it. */
export function keyLabel(key) {
  if (!IS_MAC) return key;
  // Cmd+Tab belongs to the system; the Control key is the one that goes through tabs.
  return key.replace(/Ctrl\+(?=(Shift\+)?Tab$)/, '\u2303').replace(/Ctrl\+/g, '\u2318').replace(/Shift\+/g, '\u21E7').replace(/Alt\+/g, '\u2325');
}
