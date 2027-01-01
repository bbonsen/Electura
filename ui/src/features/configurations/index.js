// Board configurations: products made from one schematic. The panel on the left says which one the
// sheets and the board show; the table sets every component against every configuration, and holds the
// layouts. The commands `config.*` of the core do the work, always on the whole project.

import { register, style, openDialog, refresh, helpButton } from '../../shell.js';
import { state, on, configuration, layoutInView, showConfiguration, wholeProject, replaceWhole } from '../../store.js';
import { withLibraryFootprints } from '../../board/board.js';
import { call } from '../../core.js';
import { nextFrame } from '../../frame.js';
import { h, icon, toast, fail, showMenu } from '../../ui.js';

style(new URL('./configurations.css', import.meta.url));

const plural = (n, one, many = one + 's') => `${n} ${n === 1 ? one : many}`;
const configurations = () => state.project?.configurations || [];
const used = () => configurations().length > 0 || (state.project?.layouts || []).length > 0;

// ---- what there is -----------------------------------------------------------------------------------

let known = { rev: -1, project: null, view: null };
/** Every component against every configuration, and the layouts, as `config.overview` gives them. */
export function overview() {
  if (known.rev !== state.rev || known.project !== state.project) {
    known = { rev: state.rev, project: state.project, view: call('config.overview', { project: withLibraryFootprints(wholeProject()) }) };
  }
  return known.view;
}

/** Do something with the whole project, as one undo step. The command gives the project back. */
function change(command, args, { show = state.config, footprints = false } = {}) {
  const project = wholeProject();
  const reply = call(command, { project: footprints ? withLibraryFootprints(project) : project, ...args });
  replaceWhole(reply.project, reply.config || show);
  return reply;
}

/** For handlers: a refusal of the core is said, and what is on screen is put right again. */
const act = (fn) => (e) => { try { return fn(e); } catch (err) { fail(err); draw(); } };

function choose(id) {
  if (!showConfiguration(id)) {
    toast('This configuration uses a layout the project does not have. Give it another one in the table.', 'error');
    drawSoon();
  }
}

function next() {
  const all = configurations();
  if (all.length < 2) return toast('There is no other configuration.');
  choose(all[(all.findIndex((c) => c.id === state.config) + 1) % all.length].id);
  toast(`Showing ${configuration().name}.`);
}

export function updateAll() {
  const { layouts } = change('config.sync', {}, { footprints: true });
  const said = layouts.map(({ name, report: r }) => [name, [['added', r.added], ['removed', r.removed], ['changed', r.changed]].filter(([, l]) => l.length).map(([word, l]) => `${l.length} ${word}`).join(', ')]).filter(([, text]) => text);
  toast(said.length ? said.map(([name, text]) => `${name}: ${text}`).join('. ') + '.' : 'Every layout already matches the schematic.');
}

const sizeOf = (l) => (l?.size ? `${l.size.map((v) => String(Math.round(v * 10) / 10)).join(' × ')} mm` : 'no outline yet');

// ---- the panel -----------------------------------------------------------------------------------------

let panel = null;

function drawPanel() {
  if (!panel || !used()) return;
  const { configurations: all, layouts } = overview();
  const c = all.find((x) => x.id === state.config);
  const layout = layouts.find((l) => l.id === (c ? c.layout : layoutInView()));
  const facts = [layout ? `${layout.name}, ${sizeOf(layout)}` : 'No board yet'];
  if (c) facts.push([c.notFitted && `${c.notFitted} not fitted`, c.leftOut && `${c.leftOut} left out`].filter(Boolean).join(', ') || 'Everything fitted');
  const behind = layouts.filter((l) => l.behind);
  panel.replaceChildren(...[
    all.length ? h('select', { 'aria-label': 'Configuration', onchange: act((e) => { const v = e.target.value; e.target.blur?.(); choose(v); }) },
      all.map((x) => h('option', { value: x.id, selected: x.id === state.config }, x.name))) : null,
    h('div', { class: 'config-facts' }, facts.map((t) => h('div', {}, t))),
    behind.length ? h('div', { class: 'config-behind' },
      h('span', {}, `Behind the schematic: ${behind.map((l) => l.name).join(', ')}`),
      h('button', { class: 'outline small', onclick: act(updateAll) }, layouts.length > 1 ? 'Update all layouts' : 'Update the layout')) : null,
  ].filter(Boolean));
}

// ---- the table -------------------------------------------------------------------------------------------

let dialog = null;
/**
 * `adding`: null, 'config' or 'layout', and `form` what is being filled in for it: the dialog draws itself
 * again after every change of the project and must not lose that. `picked`: sources of the rows that are ticked.
 */
const now = { filter: '', differences: false, picked: new Set(), adding: null, form: null, target: null };

const MARK = { fitted: ['✓', 'fitted'], notFitted: ['✕', 'not fitted'], leftOut: ['–', 'left out of the layout'] };

function rows(view) {
  const words = now.filter.toLowerCase().split(/\s+/).filter(Boolean);
  return view.components.filter((c) => (!now.differences || new Set(c.uses).size > 1)
    && words.every((w) => `${c.ref} ${c.value} ${c.footprint}`.toLowerCase().includes(w)));
}

function toggle(row, i, view, anchor) {
  const c = view.configurations[i];
  if (row.uses[i] !== 'leftOut') return change('config.fit', { config: c.id, components: [row.source], fitted: row.uses[i] !== 'fitted' });
  const layout = view.layouts.find((l) => l.id === c.layout);
  showMenu(anchor, [{ heading: `${row.ref} is not on ${layout.name}` }, { label: 'Take it in again', action: act(() => leaveOut(c.layout, [row.source], false)) }]);
}

function leaveOut(layout, components, out) {
  change('config.leaveOut', { layout, components, out }, { footprints: true });
}

const nameField = (label, value, commit) => h('input', {
  type: 'text', class: 'config-name', size: 9, value, 'aria-label': label, title: 'Click to rename',
  onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); if (e.key === 'Escape') { e.preventDefault(); e.target.value = value; e.target.blur(); } },
  onchange: act((e) => { if (e.target.value.trim() !== value) commit(e.target.value); }),
});

const options = (list, value) => list.map(([v, text]) => h('option', { value: v, selected: v === value }, text));

function column(c, view) {
  const seen = c.id === state.config;
  return h('th', { class: seen ? 'seen' : '' },
    nameField('Name of the configuration', c.name, (name) => change('config.change', { config: c.id, name })),
    view.layouts.length ? h('select', { 'aria-label': `Layout of ${c.name}`, title: 'The layout it uses', onchange: act((e) => change('config.change', { config: c.id, layout: e.target.value })) },
      options([...(c.lost ? [[c.layout, 'missing layout']] : []), ...view.layouts.map((l) => [l.id, l.name])], c.layout)) : null,
    h('div', { class: 'config-column-foot' },
      h('span', {}, `${c.fitted} fitted`),
      seen ? h('span', { class: 'config-seen' }, 'in view') : h('button', { class: 'plain small', disabled: c.lost, onclick: () => choose(c.id) }, 'Show'),
      h('button', { class: 'icon small', title: `Delete ${c.name}`, 'aria-label': `Delete ${c.name}`, onclick: act(() => remove(c)) }, icon('trash'))));
}

function remove(c) {
  change('config.remove', { config: c.id });
  toast(`Deleted ${c.name}. Its layout stays. Undo brings it back.`);
}

function table(view) {
  const list = rows(view);
  const all = list.length > 0 && list.every((r) => now.picked.has(r.source));
  const pick = (sources, on_) => { for (const s of sources) if (on_) now.picked.add(s); else now.picked.delete(s); draw(); };
  return h('table', { class: 'config-table' },
    h('thead', {}, h('tr', {},
      h('th', { class: 'config-tick' }, h('input', { type: 'checkbox', checked: all, 'aria-label': 'Select all components shown', onchange: (e) => pick(list.map((r) => r.source), e.target.checked) })),
      h('th', { class: 'config-part' }, 'Component'),
      view.configurations.map((c) => column(c, view)))),
    h('tbody', {}, list.map((r) => h('tr', { class: now.picked.has(r.source) ? 'picked' : '' },
      h('td', { class: 'config-tick' }, h('input', { type: 'checkbox', checked: now.picked.has(r.source), 'aria-label': `Select ${r.ref}`, onchange: (e) => pick([r.source], e.target.checked) })),
      h('td', { class: 'config-part', title: r.footprint }, h('strong', {}, r.ref), ' ', h('span', { class: 'muted' }, r.value)),
      r.uses.map((use, i) => h('td', { class: view.configurations[i].id === state.config ? 'seen' : '' },
        h('button', {
          class: `config-use ${use}`, dataset: { cell: `${r.source}:${view.configurations[i].id}` },
          title: `${r.ref} in ${view.configurations[i].name}: ${MARK[use][1]}`, 'aria-label': `${r.ref} in ${view.configurations[i].name}: ${MARK[use][1]}`,
          onclick: act((e) => toggle(r, i, view, e.currentTarget)),
        }, MARK[use][0])))))));
}

/** What to do with the rows that are ticked. */
function pickedBar(view) {
  const sources = view.components.filter((r) => now.picked.has(r.source)).map((r) => r.source);
  if (!sources.length) return h('span', { class: 'muted' }, 'Click a mark to change it. Tick rows to change several at once.');
  if (!view.configurations.some((c) => c.id === now.target)) now.target = state.config ?? view.configurations[0].id;
  const c = view.configurations.find((x) => x.id === now.target);
  const layout = view.layouts.find((l) => l.id === c.layout);
  const at = view.configurations.indexOf(c);
  const uses = view.components.filter((r) => now.picked.has(r.source)).map((r) => r.uses[at]);
  const here = sources.filter((_, i) => uses[i] !== 'leftOut');
  const fit = (fitted) => act(() => change('config.fit', { config: c.id, components: here, fitted }));
  return h('div', { class: 'config-picked' },
    h('strong', {}, plural(sources.length, 'component')), h('span', {}, 'in'),
    h('select', { 'aria-label': 'Configuration to change', onchange: (e) => { now.target = e.target.value; draw(); } }, options(view.configurations.map((x) => [x.id, x.name]), c.id)),
    h('button', { class: 'outline small', disabled: !here.length, onclick: fit(true) }, 'Fit'),
    h('button', { class: 'outline small', disabled: !here.length, onclick: fit(false) }, 'Do not fit'),
    layout ? h('button', { class: 'outline small', disabled: !here.length, title: `No footprint at all on ${layout.name}, in every configuration that uses it`, onclick: act(() => leaveOut(layout.id, here, true)) }, `Leave out of ${layout.name}`) : null,
    layout && here.length < sources.length ? h('button', { class: 'outline small', onclick: act(() => leaveOut(layout.id, sources.filter((s) => !here.includes(s)), false)) }, 'Take in again') : null);
}

// ---- layouts ---------------------------------------------------------------------------------------------

function layoutView(l, view) {
  const by = l.usedBy.map((id) => view.configurations.find((c) => c.id === id)?.name);
  const r = l.behind;
  return h('div', { class: 'config-layout' + (l.id === layoutInView() ? ' seen' : '') },
    h('div', { class: 'config-layout-head' },
      nameField('Name of the layout', l.name, (name) => change('config.renameLayout', { layout: l.id, name })),
      h('button', { class: 'icon small', disabled: by.length > 0 || view.layouts.length < 2, title: by.length ? 'A configuration uses it' : 'Delete this layout', 'aria-label': `Delete the layout ${l.name}`, onclick: act(() => { change('config.removeLayout', { layout: l.id }); toast(`Deleted the layout ${l.name}. Undo brings it back.`); }) }, icon('trash'))),
    h('div', { class: 'muted' }, `${sizeOf(l)}, ${plural(l.layers, 'layer')}, ${plural(l.components, 'component')}`),
    h('div', { class: 'muted' }, by.length ? `Used by ${by.join(', ')}` : view.configurations.length ? 'Not used by any configuration' : 'The board of this project'),
    r ? h('div', { class: 'config-warn' }, `Behind the schematic: ${[[r.added, 'to add'], [r.removed, 'to remove'], [r.changed, 'changed']].filter(([x]) => x.length).map(([x, word]) => `${x.join(', ')} ${word}`).join('; ')}`) : null);
}

function layoutList(view) {
  return h('section', {}, h('h3', {}, 'Layouts'),
    view.layouts.length ? null : h('p', {}, 'This project has no board yet. Create it in board mode first; then you can add another layout.'),
    view.layouts.map((l) => layoutView(l, view)),
    view.layouts.some((l) => l.behind) ? h('button', { class: 'outline small', onclick: act(updateAll) }, view.layouts.length > 1 ? 'Update all layouts' : 'Update the layout') : null,
    view.layouts.length && now.adding !== 'layout' ? h('button', { class: 'outline small', onclick: () => add('layout') }, 'Add a layout…') : null,
    now.adding === 'layout' ? (now.form ||= layoutForm(view)) : null);
}

// ---- adding ----------------------------------------------------------------------------------------------

function add(what) {
  now.adding = what;
  now.form = null;
  draw();
  dialog.querySelector('.config-form input')?.focus();
}

const field = (label, control) => h('label', { class: 'config-field' }, h('span', {}, label), control);

function form(submit, ...fields) {
  const go = act(() => { submit(); });
  return h('form', { class: 'config-form', onsubmit: (e) => { e.preventDefault(); go(e); } }, ...fields,
    h('div', { class: 'config-buttons' }, h('button', { class: 'primary small', type: 'submit' }, 'Add'), h('button', { class: 'outline small', type: 'button', onclick: () => { now.adding = null; draw(); } }, 'Cancel')));
}

/** Copy and empty layouts to choose from: 'copy:<id>' or 'empty'. */
const newLayouts = (view) => [...view.layouts.map((l) => [`copy:${l.id}`, `New, as a copy of ${l.name}`]), ['empty', 'New and empty']];
const from = (choice) => (choice.startsWith('copy:') ? { from: choice.slice(5) } : {});

function layoutForm(view) {
  const name = h('input', { type: 'text', placeholder: 'Small', 'aria-label': 'Name of the new layout' });
  const start = h('select', { 'aria-label': 'Start with' }, options(newLayouts(view), `copy:${layoutInView()}`));
  return form(() => {
    const reply = call('config.addLayout', { project: withLibraryFootprints(wholeProject()), name: name.value, ...from(start.value) });
    now.adding = null;
    replaceWhole(reply.project);
    toast(`Added the layout ${name.value.trim()}. Choose it for a configuration to work on it.`);
  }, field('Name', name), field('Start with', start));
}

/**
 * Add a configuration as one step, and show it. `layout` is 'use:<id>', or 'copy:<id>' or 'empty' for
 * a new one with the same name; `like` the configuration to fit the same components as.
 */
export function addConfiguration({ name, layout, like }) {
  let project = wholeProject();
  let id = layout;
  if (layout === 'empty' || layout?.startsWith('copy:')) {
    ({ project, layout: id } = call('config.addLayout', { project: withLibraryFootprints(project), name, ...from(layout) }));
  } else if (layout) id = layout.slice(4);
  const reply = call('config.add', { project, name, ...(id == null ? {} : { layout: id }), ...(like ? { like } : {}) });
  replaceWhole(reply.project, reply.config);
  return reply.config;
}

function configurationForm(view) {
  const name = h('input', { type: 'text', placeholder: 'Without lights', 'aria-label': 'Name of the new configuration' });
  const layout = view.layouts.length ? h('select', { 'aria-label': 'Layout' }, options([...view.layouts.map((l) => [`use:${l.id}`, `${l.name}, shared`]), ...newLayouts(view)], `use:${layoutInView()}`)) : null;
  const like = view.configurations.length ? h('select', { 'aria-label': 'Fitted as in' }, options([['', 'The schematic'], ...view.configurations.map((c) => [c.id, c.name])], state.config)) : null;
  return form(() => {
    const first = !view.configurations.length;
    addConfiguration({ name: name.value, layout: layout?.value, like: like?.value });
    now.adding = null;
    draw();
    dialog.querySelector('th.seen')?.scrollIntoView?.({ inline: 'nearest', block: 'nearest' });
    toast(first ? `Added. What the project was so far is the configuration ${configurations()[0].name}.` : `Added ${configuration().name}. It is in view now.`);
  }, field('Name', name), layout ? field('Layout', layout) : null, like ? field('Fitted as in', like) : null);
}

// ---- the dialog ------------------------------------------------------------------------------------------

function draw() {
  if (!dialog?.open && !opening) return;
  const view = overview();
  const none = !view.configurations.length;
  const keep = ['.config-main', '.config-side'].map((s) => [s, dialog.querySelector(s)?.scrollTop || 0]);
  const active = document.activeElement;
  const focused = active?.dataset?.cell;
  const filtering = active?.classList?.contains('config-filter');
  const filter = h('input', { type: 'text', class: 'config-filter', placeholder: 'Filter components', 'aria-label': 'Filter components', value: now.filter, oninput: (e) => { now.filter = e.target.value; draw(); } });
  dialog.replaceChildren(
    h('div', { class: 'dialog-head' },
      h('strong', { class: 'config-title' }, 'Board configurations'),
      none ? null : filter,
      none ? null : h('label', { class: 'config-only' }, h('input', { type: 'checkbox', checked: now.differences, onchange: (e) => { now.differences = e.target.checked; draw(); } }), 'Only differences'),
      h('span', { class: 'spacer' }),
      none ? null : h('button', { class: 'outline', onclick: () => add('config') }, 'Add a configuration…'),
      h('button', { class: 'outline', onclick: () => dialog.close() }, 'Close'), helpButton('dialog/configurations')),
    h('div', { class: 'config-body' },
      h('div', { class: 'config-main' }, none
        ? h('div', { class: 'config-start' }, h('h3', {}, 'One schematic, several products'),
          h('p', {}, 'A configuration is a product you make from this schematic. It has its own layout, or shares one and leaves some components unfitted. Values and part numbers are the same in all of them.'),
          now.adding === 'config' ? (now.form ||= configurationForm(view)) : h('button', { class: 'primary', onclick: () => add('config') }, 'Add a configuration…'))
        : [table(view), rows(view).length ? null : h('div', { class: 'empty' }, now.differences && !now.filter ? 'All configurations have the same components.' : 'No component fits this filter.')]),
      h('div', { class: 'config-side' },
        now.adding === 'config' && !none ? h('section', {}, h('h3', {}, 'New configuration'), now.form ||= configurationForm(view)) : null,
        layoutList(view))),
    h('div', { class: 'dialog-foot' }, none ? null : pickedBar(view)));
  for (const [s, top] of keep) { const el = dialog.querySelector(s); if (el) el.scrollTop = top; }
  if (now.form?.contains(active)) active.focus();
  if (focused) [...dialog.querySelectorAll('[data-cell]')].find((x) => x.dataset.cell === focused)?.focus();
  if (filtering) { filter.focus(); filter.setSelectionRange?.(now.filter.length, now.filter.length); }
}

let opening = false;
function open() {
  Object.assign(now, { filter: '', differences: false, adding: null, target: null });
  now.picked.clear();
  // Everything the dialog shows is there before it opens, so that it takes the right size.
  opening = true;
  try { draw(); } finally { opening = false; }
  openDialog('configurations');
}

// ---- together --------------------------------------------------------------------------------------------

/** Drawing the dialog now would take away the name that is typed or the button that is pressed. */
let pressed = false, owed = false;
const busy = () => pressed || !!document.activeElement?.classList?.contains('config-name');
function settle() {
  if (owed) setTimeout(() => { owed = false; drawSoon(); });
}

let soon = false;
function drawSoon() {
  if (soon) return;
  soon = true;
  nextFrame(() => {
    soon = false;
    try {
      drawPanel();
      if (dialog?.open) { if (busy()) owed = true; else draw(); }
    } catch (err) { console.error(err); }
  });
}

let shown = null;
function changed() {
  // The panel comes with the first configuration, and goes with the last.
  if (shown !== used()) { shown = used(); refresh(); }
  drawSoon();
}
for (const evt of ['project', 'config', 'analysis']) on(evt, changed);
on('change', () => { if (dialog?.open || shown !== used()) changed(); });

register({
  id: 'configurations',
  menu: [{ menu: 'tools', group: 'Products', label: 'Board configurations…', action: open }],
  commands: [{ id: 'next-configuration', title: 'Show the next configuration', when: () => configurations().length > 1, run: next }],
  panels: [{ id: 'configuration', side: 'left', title: 'Configuration', order: -2, when: used, className: 'config-panel', head: () => h('button', { class: 'plain small', title: 'All configurations and layouts side by side', onclick: open }, 'Compare…'), mount: (el) => { panel = el; drawSoon(); } }],
  dialogs: [{ id: 'configurations', className: 'sheet-dialog config-dialog', mount: (el) => {
    dialog = el;
    el.addEventListener('pointerdown', () => { pressed = true; });
    for (const evt of ['pointerup', 'pointercancel']) window.addEventListener(evt, () => { pressed = false; settle(); });
    el.addEventListener('focusout', settle);
  } }],
});
