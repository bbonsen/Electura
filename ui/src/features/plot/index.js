// The sheets on paper: choose the paper, fill in the title block, look at every page and save them as
// PDF or SVG. The core draws the pages (`plot.*`); the preview is the SVG it would write.

import { register, style, openDialog } from '../../shell.js';
import { state, mutate, pathKey } from '../../store.js';
import { call } from '../../core.js';
import { saveDataFile, saveTextFile, saveTextFiles } from '../../platform.js';
import { h, icon, toast, fail } from '../../ui.js';

style(new URL('./plot.css', import.meta.url));

/** What the dialog shows. `only` prints the sheet on screen and no other. */
const now = { paper: '', mono: false, only: false, config: null, pages: [], page: 0, error: null };
let dialog = null;

/** Today, here, as the title block writes it. */
export function today(d = new Date()) {
  const two = (n) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
}

const request = () => ({
  project: state.project,
  options: { mono: now.mono, date: today(), ...(now.paper ? { paper: now.paper } : {}), ...(now.only ? { sheet: pathKey() } : {}) },
  ...(now.config ? { config: now.config } : {}),
});

function update() {
  const path = now.pages[now.page]?.path;
  try {
    now.pages = call('plot.svg', request()).pages;
    now.error = null;
  } catch (err) {
    now.pages = [];
    now.error = String(err.message || err);
  }
  now.page = Math.max(0, now.pages.findIndex((p) => p.path === path));
  draw();
}

const act = (fn) => async () => { try { await fn(); } catch (err) { fail(err); } };

async function savePdf() {
  const file = call('plot.pdf', request());
  const bytes = Uint8Array.from(atob(file.data), (c) => c.charCodeAt(0));
  if (await saveDataFile(file.name, bytes, { description: 'PDF', ext: ['pdf'] })) toast([`Saved ${file.name}.`, ...file.notes].join(' '));
}

async function saveSvg() {
  const files = now.pages.map((p) => ({ name: p.name, text: p.svg }));
  const saved = files.length === 1 ? await saveTextFile(files[0].name, files[0].text, { description: 'SVG drawing', ext: ['svg'] }) : await saveTextFiles(files);
  if (saved) toast(files.length === 1 ? `Saved ${files[0].name}.` : `Saved ${files.length} drawings.`);
}

// ---- drawing -----------------------------------------------------------------------------------------

const field = (label, control) => h('div', { class: 'field' }, h('label', {}, label), control);
const pick = (label, value, options, choose) => field(label, h('select', { 'aria-label': label, onchange: (e) => { choose(e.target.value); update(); } },
  options.map(([v, text]) => h('option', { value: v, selected: v === value }, text))));

/** A line of the title block. It is a fact about the project, so it goes with the file and can be undone. */
function fact(key, label, placeholder) {
  const value = () => state.project.meta?.[key] || '';
  return field(label, h('input', {
    value: value(), placeholder, spellcheck: false, 'aria-label': label,
    onchange: (e) => {
      const text = e.target.value.trim();
      if (text === value()) return;
      mutate((p) => { p.meta = { ...(p.meta || {}) }; if (text) p.meta[key] = text; else delete p.meta[key]; });
      update();
    },
    onkeydown: (e) => { if (e.key === 'Enter') e.target.blur(); },
  }));
}

function side() {
  const configs = state.project.configurations || [];
  const papers = call('plot.papers').map((p) => [p.name, `${p.name} · ${p.width} × ${p.height} mm`]);
  return h('div', { class: 'plot-side' },
    h('section', {}, h('h3', {}, 'Paper'),
      pick('Size', now.paper, [['', 'Smallest that fits'], ...papers], (v) => { now.paper = v; }),
      pick('Colours', now.mono ? 'mono' : 'color', [['color', 'As on the light sheet'], ['mono', 'Black only']], (v) => { now.mono = v === 'mono'; }),
      pick('Sheets', now.only ? 'one' : 'all', [['all', 'All sheets'], ['one', 'The sheet on screen']], (v) => { now.only = v === 'one'; }),
      configs.length ? pick('Fitted as in', now.config || '', [['', 'The drawing'], ...configs.map((c) => [c.id, c.name])], (v) => { now.config = v || null; }) : null,
      h('p', { class: 'plot-size' })),
    h('section', {}, h('h3', {}, 'Title block'),
      fact('title', 'Title', state.project.name),
      fact('company', 'Company', 'none'),
      fact('revision', 'Revision', 'none'),
      fact('date', 'Date', `${today()} (today)`),
      h('p', {}, 'These are saved with the project. KiCad gets them too.')));
}

function look() {
  const page = now.pages[now.page];
  if (!page) return h('div', { class: 'plot-look' }, h('div', { class: 'empty' }, now.error || 'There is nothing to print.'));
  const step = (d, title, name) => h('button', { class: 'icon small', title, 'aria-label': title, disabled: !now.pages[now.page + d], onclick: () => { now.page += d; draw(); } }, icon(name));
  return h('div', { class: 'plot-look' },
    h('div', { class: 'plot-page' }, h('img', { alt: `${page.title}, page ${page.number} of ${page.count}`, src: 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(page.svg) })),
    h('div', { class: 'plot-bar' }, now.pages.length > 1 ? step(-1, 'Previous page', 'M15 6l-6 6 6 6') : null,
      h('span', { class: 'name' }, `${page.title} · page ${page.number} of ${page.count}`),
      now.pages.length > 1 ? step(1, 'Next page', 'M9 6l6 6-6 6') : null));
}

function foot() {
  const ready = now.pages.length > 0;
  return h('div', { class: 'dialog-foot' },
    h('span', { class: 'muted' }, 'Print the PDF from any PDF reader, at its actual size.'), h('span', { class: 'spacer' }),
    h('button', { class: 'outline', disabled: !ready, onclick: act(saveSvg) }, now.pages.length > 1 ? 'Save as SVG files' : 'Save as SVG'),
    h('button', { class: 'primary', disabled: !ready, onclick: act(savePdf) }, 'Save as PDF'));
}

/** Show the pages again. The fields stay, and with them the cursor. */
function draw() {
  const page = now.pages[now.page];
  const [, body, oldFoot] = dialog.children;
  const size = page && `${Math.round(page.scale * 100)} %`;
  body.querySelector('.plot-size').textContent = !page ? '' : page.scale < 0.999 ? `This sheet is reduced to ${size} to fit on ${page.paper}.` : `This sheet is on ${page.paper} at ${size} of its true size.`;
  body.children[1]?.remove();
  body.append(look());
  oldFoot?.remove();
  dialog.append(foot());
}

function open() {
  if (now.config && !state.project.configurations?.some((c) => c.id === now.config)) now.config = null;
  // Start with the sheet that is on screen.
  now.pages = [{ path: pathKey() }];
  now.page = 0;
  dialog.replaceChildren(
    h('div', { class: 'dialog-head' }, h('strong', { class: 'plot-title' }, 'Print the sheets'), h('span', { class: 'spacer' }),
      h('button', { class: 'outline', onclick: () => dialog.close() }, 'Close')),
    h('div', { class: 'plot-body' }, side()));
  openDialog('plot');
  update();
}

register({
  id: 'plot',
  menu: [{ menu: 'file', group: 'export', label: 'Sheets as PDF or SVG…', order: -3, action: open }],
  dialogs: [{ id: 'plot', className: 'sheet-dialog plot-dialog', mount: (el) => { dialog = el; } }],
});
