// The inspector's view of what means nothing to the circuit: notes, and lines, shapes, text boxes,
// tables and pictures on a sheet.

import { h } from '../ui.js';
import { KIND_NAMES, LINE, SIZE, canTurn, drawingBox } from '../drawings.js';

const SIZES = [['4', 'Small'], ['5', 'Normal'], ['8', 'Large'], ['12', 'Title']];
const WIDTHS = [[String(LINE), 'Normal'], ['1.2', 'Thick'], ['2.4', 'Very thick']];
const DASHES = [['solid', 'Solid'], ['dash', 'Dashed'], ['dot', 'Dotted'], ['dashDot', 'Dash and dot'], ['dashDotDot', 'Dash and two dots']];
const COLORS = [['#2563eb', 'Blue'], ['#15803d', 'Green'], ['#b91c1c', 'Red'], ['#c2410c', 'Orange'], ['#7e22ce', 'Purple'], ['#000000', 'Black']];
const AREAS = [['#dbeafe', 'Light blue'], ['#dcfce7', 'Light green'], ['#fee2e2', 'Light red'], ['#fef9c3', 'Light yellow'], ['#e5e7eb', 'Light grey']];
const FILLS = [['none', 'None'], ['body', 'As a symbol'], ['hatch', 'Hatched'], ['hatchBack', 'Hatched the other way'], ['hatchCross', 'Hatched both ways'], ['solid', 'In the colour of the line']];
const ALIGN = [['start', 'Left'], ['middle', 'Centre'], ['end', 'Right']];

/** The choices with the value that is there, when it came from elsewhere and is none of them. */
const withOwn = (list, value, name) => (list.some(([v]) => v === value) ? list : [...list, [value, name]]);
/** Set a field, or leave it out when it says what is usual. */
const put = (item, key, value, usual) => { if (value === usual) delete item[key]; else item[key] = value; };
const color = (v) => (v || '').toLowerCase();
const rounded = (v) => String(Math.round(v * 100) / 100);

function textFields(t, change, { selectField }) {
  const size = rounded(t.size ?? SIZE);
  return [
    selectField('Size', size, withOwn(SIZES, size, size), (v) => change((x) => { x.size = +v; })),
    selectField('Text colour', color(t.color), withOwn([['', 'Usual'], ...COLORS], color(t.color), t.color), (v) => change((x) => put(x, 'color', v, ''))),
    selectField('Aligned', t.align || 'start', ALIGN, (v) => change((x) => put(x, 'align', v, 'start'))),
    h('div', { class: 'field' }, h('label', {}, 'Bold'), h('label', { class: 'inline' },
      h('input', { type: 'checkbox', 'aria-label': 'Bold', checked: !!t.bold, onchange: (e) => change((x) => put(x, 'bold', e.target.checked, false)) }))),
  ];
}

const words = (text, commit) => h('textarea', {
  rows: 4, value: text || '', dataset: { focus: 'words' }, 'aria-label': 'Text', onchange: (e) => commit(e.target.value), onkeydown: (e) => e.stopPropagation(),
});

export function noteView(t, tools) {
  const change = (fn) => tools.edit(t.id, fn);
  return [
    h('div', {}, h('h3', {}, 'Note')),
    h('div', { class: 'fields' }, words(t.text, (v) => change((x) => { x.text = v; })), ...textFields(t, change, tools)),
    tools.actions(tools.rotate(), tools.duplicate(), tools.remove()),
  ];
}

/** Sheets are in units of 10 mil. */
const mm = (v) => `${Math.round(v * 2.54) / 10} mm`;

export function drawingView(d, tools) {
  const { edit, selectField } = tools;
  const change = (fn) => edit(d.id, fn);
  const b = drawingBox(d);
  const fields = [];
  if (d.t === 'box') {
    const text = (fn) => change((x) => fn(x.words));
    fields.push(words(d.words.text, (v) => text((w) => { w.text = v; })), ...textFields(d.words, text, tools));
  }
  if (d.t !== 'picture') {
    const open = (d.t === 'line' && !d.closed) || d.t === 'curve' || d.t === 'arc';
    const width = rounded(d.width ?? LINE);
    const widths = open ? WIDTHS : [...WIDTHS, ['0', 'No line']];
    fields.push(
      selectField('Line', d.dash || 'solid', DASHES, (v) => change((x) => put(x, 'dash', v, 'solid'))),
      selectField('Line width', width, withOwn(widths, width, mm(+width)), (v) => change((x) => put(x, 'width', +v, LINE))),
      selectField('Line colour', color(d.color), withOwn([['', 'Usual'], ...COLORS], color(d.color), d.color), (v) => change((x) => put(x, 'color', v, ''))));
    if (!open && d.t !== 'table') {
      // An area in a colour of its own is one choice here: the colour.
      const fill = d.fill === 'solid' && d.fillColor ? color(d.fillColor) : d.fill || 'none';
      fields.push(selectField('Filled', fill, withOwn([...FILLS, ...AREAS], fill, d.fillColor), (v) => change((x) => {
        put(x, 'fill', v.startsWith('#') ? 'solid' : v, 'none');
        put(x, 'fillColor', v.startsWith('#') ? v : undefined, undefined);
      })));
    }
  }
  const about = { table: `${d.cols?.length} columns and ${d.rows?.length} rows`, picture: 'PNG or JPEG, kept in the project' }[d.t];
  return [
    h('div', {}, h('h3', {}, KIND_NAMES[d.t]), h('div', { class: 'sub' }, [about, `${mm(b.x2 - b.x1)} × ${mm(b.y2 - b.y1)}`].filter(Boolean).join(', '))),
    fields.length ? h('div', { class: 'fields' }, fields) : null,
    h('div', { class: 'muted', style: 'font-size:12px' }, d.t === 'table' ? 'The text in a table can be read here and goes back to KiCad as it is. It cannot be changed here yet.' : 'A drawing connects nothing and no check looks at it.'),
    tools.actions(canTurn(d) ? tools.rotate() : null, tools.duplicate(), tools.remove()),
  ];
}
