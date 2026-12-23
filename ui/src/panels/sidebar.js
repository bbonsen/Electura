// Left side: the sheet hierarchy and the net list. Bottom: the electrical check.

import { h, icon, showMenu } from '../ui.js';
import { state, on, emit, sheetById, goTo, mutate, select, pathKey } from '../store.js';
import { fitView, centerOn, requestDraw } from '../editor.js';

const pathOfKey = (key) => (key === '/' ? [] : key.slice(1).split('/'));

// ---- sheets ----------------------------------------------------------------------------------

function drawSheets() {
  const tree = document.getElementById('sheet-tree');
  const rows = [];
  const reached = new Set();
  const here = pathKey();
  const walk = (sheet, path, name, depth, chain) => {
    reached.add(sheet.id);
    rows.push(h('div', {
      class: 'row' + (pathKey(path) === here ? ' active' : ''),
      style: `padding-left:${8 + depth * 14}px`,
      title: sheet.name,
      onclick: () => { goTo(path); fitView(); },
    }, icon('sheet'), h('span', { class: 'name' }, name), sheet.blocks.length ? h('span', { class: 'count' }, sheet.blocks.length) : null));
    for (const b of sheet.blocks) {
      const child = sheetById(b.sheet);
      if (child && !chain.includes(child.id)) walk(child, [...path, b.id], b.name, depth + 1, [...chain, child.id]);
    }
  };
  const root = sheetById(state.project.root);
  walk(root, [], root.name, 0, [root.id]);
  const unused = state.project.sheets.filter((s) => !reached.has(s.id));
  for (const s of unused) {
    const row = h('div', { class: 'row', title: 'Not shown by any block. Pick it under "Shows sheet" of a block to use it.' },
      icon('sheet'), h('span', { class: 'name muted' }, s.name), h('span', { class: 'tag' }, 'unused'));
    row.addEventListener('click', () => showMenu(row, [
      { label: `Delete sheet "${s.name}"`, action: () => mutate((project) => { project.sheets = project.sheets.filter((x) => x.id !== s.id); }) },
    ]));
    rows.push(row);
  }
  tree.replaceChildren(...rows);
}

function drawBreadcrumb() {
  const nav = document.getElementById('breadcrumb');
  const parts = [];
  let s = sheetById(state.project.root);
  const crumbs = [{ name: s.name, path: [] }];
  state.path.forEach((id, i) => {
    const b = s.blocks.find((x) => x.id === id);
    crumbs.push({ name: b.name, path: state.path.slice(0, i + 1) });
    s = sheetById(b.sheet);
  });
  crumbs.forEach((c, i) => {
    if (i) parts.push(h('span', { class: 'sep' }, '›'));
    parts.push(h('button', { onclick: () => { goTo(c.path); fitView(); } }, c.name));
  });
  nav.replaceChildren(...parts);
}

// ---- nets --------------------------------------------------------------------------------------

function drawNets() {
  const list = document.getElementById('net-list');
  const nets = state.analysis?.netlist?.nets || [];
  const rows = [];
  nets.forEach((net, i) => {
    if (net.nodes.length < 2 && !net.named) return;
    if (rows.length > 400) return;
    rows.push(h('div', {
      class: 'row' + (state.highlightNet === i ? ' active' : ''),
      title: net.nodes.map((n) => `${n.ref}.${n.pin}`).join(', '),
      onclick: () => {
        state.highlightNet = state.highlightNet === i ? null : i;
        emit('highlight');
        requestDraw();
      },
    }, h('span', { class: 'name' }, net.name), h('span', { class: 'count' }, net.nodes.length)));
  });
  list.replaceChildren(...(rows.length ? rows : [h('div', { class: 'muted', style: 'padding:4px 8px;font-size:12px' }, 'Nets appear here as you wire parts together.')]));
}

// ---- check -------------------------------------------------------------------------------------

function drawIssues() {
  if (state.mode === 'board') return;
  const a = state.analysis;
  const badge = document.getElementById('check-badge');
  const summary = document.getElementById('issues-summary');
  const list = document.getElementById('issues-list');
  if (!a) return;
  badge.className = 'badge ' + (a.errors ? 'error' : a.warnings ? 'warn' : 'ok');
  badge.textContent = a.errors || a.warnings || '✓';
  summary.textContent = a.errors || a.warnings
    ? [a.errors ? `${a.errors} ${a.errors === 1 ? 'error' : 'errors'}` : null, a.warnings ? `${a.warnings} ${a.warnings === 1 ? 'warning' : 'warnings'}` : null].filter(Boolean).join(', ')
    : 'No problems found';
  const names = new Map((a.netlist?.instances || []).map((i) => [i.key, i.name]));
  list.replaceChildren(...a.issues.map((issue) => h('div', {
    class: 'row',
    onclick: () => {
      goTo(pathOfKey(issue.path));
      if (issue.x != null) centerOn(issue.x, issue.y);
      select(issue.items.filter(Boolean));
    },
  }, h('span', { class: 'dot ' + issue.severity }), h('span', {}, issue.message), h('span', { class: 'where' }, names.get(issue.path) || issue.path))));
  if (!a.issues.length) list.replaceChildren(h('div', { class: 'muted', style: 'padding:6px 8px' }, 'The electrical check runs as you draw. Nothing to fix.'));
}

export function toggleIssues(open) {
  const panel = document.getElementById('issues');
  panel.classList.toggle('collapsed', open === undefined ? undefined : !open);
  requestDraw();
}

export function initSidebar() {
  for (const evt of ['change', 'nav', 'project']) on(evt, () => { drawSheets(); drawBreadcrumb(); });
  on('mode', drawIssues);
  for (const evt of ['analysis', 'highlight']) on(evt, drawNets);
  on('analysis', drawIssues);
  document.getElementById('issues-toggle').addEventListener('click', () => toggleIssues());
}
