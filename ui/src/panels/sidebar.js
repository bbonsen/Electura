// Left side: the sheet hierarchy and the net list. Bottom: the electrical check.

import { register, style, helpButton } from '../shell.js';
import { h, icon, showMenu } from '../ui.js';
import { state, on, emit, sheetById, goTo, mutate, select, setTool, pathKey } from '../store.js';
import { fitView, centerOn, requestDraw } from '../editor.js';
import { countFindings } from './findings.js';

style(new URL('./panels.css', import.meta.url));

const pathOfKey = (key) => (key === '/' ? [] : key.slice(1).split('/'));

// ---- sheets ----------------------------------------------------------------------------------

function drawSheets(tree) {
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

function drawNets(list) {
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

function status() {
  const a = state.analysis;
  return a && {
    kind: a.errors ? 'error' : a.warnings ? 'warn' : 'ok',
    badge: a.errors || a.warnings || '✓',
    text: countFindings(a) || 'No problems found',
  };
}

function drawIssues(list) {
  const a = state.analysis;
  if (!a) return;
  const names = new Map((a.netlist?.instances || []).map((i) => [i.key, i.name]));
  list.replaceChildren(...a.issues.map((issue) => h('div', {
    class: 'row',
    onclick: () => {
      goTo(pathOfKey(issue.path));
      if (issue.x != null) centerOn(issue.x, issue.y);
      select(issue.items.filter(Boolean));
    },
  }, h('span', { class: 'dot ' + issue.severity }), h('span', {}, issue.message), h('span', { class: 'where' }, names.get(issue.path) || issue.path), helpButton(`finding/erc/${issue.code}`))));
  if (!a.issues.length) list.replaceChildren(h('div', { class: 'muted', style: 'padding:6px 8px' }, 'The electrical check runs as you draw. Nothing to fix.'));
}

export function initSidebar() {
  for (const evt of ['change', 'nav', 'project']) on(evt, drawBreadcrumb);
  register({
    id: 'schematic-panels',
    panels: [
      {
        id: 'sheet-tree', side: 'left', mode: 'schematic', title: 'Sheets', on: ['change', 'nav'], draw: drawSheets,
        head: () => h('button', { class: 'icon small', title: 'Draw a sub-sheet block (S)', onclick: () => setTool('block') }, icon('plus')),
      },
      { id: 'net-list', side: 'left', mode: 'schematic', title: 'Nets', grow: true, className: 'list', on: ['analysis', 'highlight'], draw: drawNets },
      { id: 'erc', side: 'bottom', mode: 'schematic', title: 'Check', on: ['analysis'], status, draw: drawIssues },
    ],
  });
}
