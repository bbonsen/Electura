// The window of a library editor: a large dialog with a name, tools, the drawing surface and two
// side panels. The editors fill in what is theirs.

import { h, icon, hydrateIcons } from '../ui.js';
import { register, helpButton } from '../shell.js';
import { nextFrame } from '../frame.js';
import * as platform from '../platform.js';
import { Surface } from './surface.js';

const styles = document.createElement('link');
styles.rel = 'stylesheet';
styles.href = new URL('./libedit.css', import.meta.url).href;
document.head.append(styles);

/**
 * `spec`: { title, tools: [{ id, icon, tip, key } | { divider }], hints, grids: [[value, label]],
 * grid, adapter, zoom, options(tool) -> elements, status(surface) -> text, actions: elements,
 * drawLeft(el), drawRight(el), save() }
 */
export function createFrame(spec) {
  const canvas = h('canvas', { 'aria-label': 'Drawing' });
  const el = {
    name: h('input', { class: 'le-name', spellcheck: false, 'aria-label': 'Name', placeholder: 'Name' }),
    title: h('strong'), left: h('div', { class: 'le-side left' }), right: h('div', { class: 'le-side right' }),
    tools: h('div', { class: 'le-tools', role: 'toolbar', 'aria-label': 'Drawing tools' }), options: h('div', { class: 'le-options' }),
    hint: h('span'), position: h('span', { style: 'margin-left:auto;font-variant-numeric:tabular-nums' }), note: h('span', { class: 'muted' }),
    undo: h('button', { class: 'icon', title: 'Undo (Ctrl+Z)', dataset: { icon: 'undo' }, onclick: () => surface.undo() }),
    redo: h('button', { class: 'icon', title: 'Redo (Ctrl+Shift+Z)', dataset: { icon: 'redo' }, onclick: () => surface.redo() }),
    save: h('button', { class: 'primary', onclick: () => spec.save() }, 'Save'),
  };
  const grid = h('select', { title: 'Grid', onchange: (e) => { surface.grid = +e.target.value; surface.redraw(); canvas.focus(); } },
    spec.grids.map(([v, label]) => h('option', { value: v, selected: v === spec.grid }, label)));
  const dialog = h('dialog', { class: 'sheet-dialog libedit', dataset: { help: `dialog/${spec.id}` } },
    h('div', { class: 'dialog-head' }, el.title, el.name, el.undo, el.redo, h('span', { class: 'spacer' }), ...(spec.actions || []), helpButton(`dialog/${spec.id}`)),
    h('div', { class: 'le-body' }, el.left,
      h('div', { class: 'le-stage' }, canvas, el.tools, el.options,
        h('div', { class: 'le-status' }, el.hint, el.position, grid,
          h('button', { class: 'icon small', title: 'Fit to window (F)', dataset: { icon: 'fit' }, onclick: () => surface.fit() }))),
      el.right),
    h('div', { class: 'dialog-foot' }, el.note, h('span', { class: 'spacer' }), h('button', { onclick: () => close() }, 'Cancel'), el.save));
  document.body.append(dialog);
  hydrateIcons(dialog);

  const surface = new Surface(canvas, spec.adapter, { grid: spec.grid, ...spec.zoom });

  for (const t of spec.tools) {
    el.tools.append(t.divider ? h('div', { class: 'divider' }) : h('button', {
      dataset: { tool: t.id }, title: t.key ? `${t.tip} (${t.key})` : t.tip, 'aria-label': t.tip,
      onclick: () => { surface.setTool(t.id); canvas.focus(); },
    }, icon(t.icon)));
  }

  const drawTools = () => {
    for (const b of el.tools.querySelectorAll('button')) b.classList.toggle('active', b.dataset.tool === surface.tool);
    el.hint.replaceChildren(spec.hints[surface.tool] || '', ' ', helpButton(`tool/${spec.id}/${surface.tool}`));
    el.options.replaceChildren(...(spec.options?.(surface.tool) || []));
  };
  // A field that commits because its panel is being redrawn would commit into the next selection.
  let queued = null;
  const drawPanels = () => {
    queued?.();
    queued = null;
    if (!dialog.open) return;
    const scroll = [el.left.scrollTop, el.right.scrollTop];
    spec.drawLeft(el.left);
    spec.drawRight(el.right);
    [el.left.scrollTop, el.right.scrollTop] = scroll;
    el.undo.disabled = !surface.undoStack.length;
    el.redo.disabled = !surface.redoStack.length;
    if (document.activeElement !== el.name) el.name.value = surface.doc.name || '';
  };
  const panels = () => { queued ||= nextFrame(drawPanels); };
  surface.on('tool', drawTools);
  for (const evt of ['change', 'selection', 'tool']) surface.on(evt, panels);
  const drawPosition = () => {
    const c = surface.cursor;
    el.position.textContent = c ? [spec.status?.(surface) || surface.measure(), `${c[0]}, ${c[1]}`].filter(Boolean).join('  ·  ') : '';
  };
  surface.on('cursor', drawPosition);
  surface.on('placed', drawPosition);
  el.name.addEventListener('change', () => surface.edit((d) => { d.name = el.name.value.trim(); }));

  async function close(force = false) {
    if (!force && surface.dirty && !await platform.confirm('Close without saving your changes?')) return;
    dialog.close();
  }
  platform.onLeave(() => dialog.open && surface.dirty && `${surface.doc.name || 'Your drawing'} is not saved in your library. Quit without saving it?`);
  dialog.addEventListener('cancel', (e) => { e.preventDefault(); close(); });
  dialog.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') { e.preventDefault(); document.activeElement?.blur(); return void spec.save(); }
    if (e.target.closest?.('input, select, textarea')) {
      if (e.key === 'Escape') { e.preventDefault(); canvas.focus(); } else if (e.key === 'Enter' && e.target === el.name) canvas.focus();
      return;
    }
    if (e.target.closest?.('button') && (e.key === ' ' || e.key === 'Enter')) return;
    const mod = e.ctrlKey || e.metaKey || e.altKey;
    const tool = !mod && spec.tools.find((t) => t.key?.toLowerCase() === e.key.toLowerCase());
    if (tool) { surface.setTool(tool.id); e.preventDefault(); }
    else if (surface.key(e)) e.preventDefault();
    // With nothing left to step back from, Escape leaves the editor (the dialog's cancel event).
  });
  dialog.addEventListener('keyup', (e) => { if (e.key === ' ') surface.panKey = false; });

  return {
    dialog, surface, el, panels, close, drawTools,
    open(doc, { title, note = '' }) {
      el.title.textContent = title;
      el.note.textContent = note;
      if (!dialog.open) dialog.showModal();
      surface.reset(doc);
      el.name.value = doc.name || '';
      surface.fit();
      drawPanels(); // at once: a click must not meet the lists of the drawing before
      nextFrame(() => { surface.fit(); if (doc.name) canvas.focus(); else el.name.focus(); });
    },
  };
}

/** The keys of an editor for the list in the help: its tools. */
export const keysOf = (tools, group) => tools.filter((t) => t.key).map((t) => ({ key: t.key, title: t.tip, group }));
register({
  id: 'library-editors',
  // What surface.js reads, and the saving above.
  keys: [
    ['R', 'Turn what is selected or being placed'], ['X', 'Mirror'], ['Del / Backspace', 'Delete what is selected; while drawing, take back a corner'], ['Enter', 'Finish the line or shape'],
    ['ArrowLeft / ArrowRight / ArrowUp / ArrowDown', 'Move by one grid step, with Shift by ten'], ['F', 'Fit to window'], ['Space', 'Hold and drag to move the drawing'], ['Esc', 'One step back; with nothing left, close the editor'],
    ['Ctrl+Z', 'Undo'], ['Ctrl+Shift+Z / Ctrl+Y', 'Redo'], ['Ctrl+A', 'Select all'], ['Ctrl+D', 'Duplicate'], ['Ctrl+S', 'Save in your library'],
  ].map(([key, title]) => ({ key, title, group: 'In the symbol and footprint editors' })),
});

/** Findings of a check as a panel section's content; a click selects what a finding is about. */
export function findings(issues, okText, onPick) {
  if (!issues.length) return [h('div', { class: 'le-ok' }, okText)];
  return issues.map((i) => h('div', { class: 'with-help' }, h('button', { class: 'le-finding ' + i.severity, onclick: () => i.items?.length && onPick(i.items) }, i.message), helpButton(`finding/library/${i.code}`)));
}

/** `Name with spaces` -> `Name_with_spaces`, for an id. */
export const slug = (name) => name.trim().replace(/[^\w.+-]+/g, '_');
