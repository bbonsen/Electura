// The help pages as they are written: the part of Markdown they use, read into plain data. view.js
// makes a page of it, search.js searches it, and the tests check the links in it. GitHub shows the
// same files, so what is only for the app is in comments, which GitHub leaves out:
//
//   <!-- help ... -->           what the section explains, one topic per line (see shell.js, help())
//   <!-- keys --> ... <!-- /keys -->     the app puts the keys of the registry here
//   <!-- version -->            the app puts its version here

/** 'Copper zones & pours' -> 'copper-zones--pours', as GitHub makes the anchor of a heading. */
export const slug = (title) => title.toLowerCase().replace(/[^\p{L}\p{N}\s_-]/gu, '').replace(/\s/g, '-');

/** Text in `code` that is a key shows as one. */
export const KEY = /^((Ctrl|Shift|Alt)\+)*([A-Z0-9?/+=-]|F\d{1,2}|Esc|Enter|Space|Del|Backspace|Tab|Page (Up|Down)|Ctrl|Shift|Alt|[←→↑↓])$/;

const INLINE = /`([^`]+)`|\*\*(.+?)\*\*|\*([^*\s](?:[^*]*[^*\s])?)\*|\[([^\]]+)\]\(([^)\s]+)\)/g;

/** Words with what is marked in them: ['text', { code }, { strong: [...] }, { em: [...] }, { link, to }]. */
export function inline(text) {
  const out = [];
  let at = 0;
  for (const m of text.matchAll(INLINE)) {
    if (m.index > at) out.push(text.slice(at, m.index));
    at = m.index + m[0].length;
    if (m[1]) out.push({ code: m[1] });
    else if (m[2]) out.push({ strong: inline(m[2]) });
    else if (m[3]) out.push({ em: inline(m[3]) });
    else out.push({ link: inline(m[4]), to: m[5] });
  }
  if (at < text.length) out.push(text.slice(at));
  return out;
}

/** What is left of it without the marks, for the search. */
export const plain = (parts) => parts.map((p) => (typeof p === 'string' ? p : p.code ?? plain(p.strong || p.em || p.link))).join('');

const ITEM = /^(\s*)(?:([*-])|(\d+)\.)\s+(.*)$/;
const cells = (line) => line.trim().replace(/^\||\|$/g, '').split(/(?<!\\)\|/).map((c) => inline(c.trim().replaceAll('\\|', '|')));
/** Whether a line begins something of its own, and so ends the paragraph before it. */
const begins = (line) => !line.trim() || /^(#{1,6}\s|```|\||>|<!--)/.test(line) || ITEM.test(line);

/** Blocks from lines: { p }, { list, ordered }, { table: { head, rows } }, { pre }, { note }, { keys } and { version }. */
function blocks(lines) {
  const out = [];
  for (let i = 0; i < lines.length;) {
    const line = lines[i];
    if (!line.trim()) { i++; continue; }
    if (/^<!-- keys -->/.test(line)) {
      while (i < lines.length && !/^<!-- \/keys -->/.test(lines[i])) i++;
      i++;
      out.push({ keys: true });
    } else if (/^<!-- version -->/.test(line)) { out.push({ version: true }); i++; }
    else if (line.startsWith('<!--')) { while (i < lines.length && !lines[i].includes('-->')) i++; i++; }
    else if (line.startsWith('```')) {
      const from = ++i;
      while (i < lines.length && !lines[i].startsWith('```')) i++;
      out.push({ pre: lines.slice(from, i++).join('\n') });
    } else if (line.startsWith('|')) {
      const from = i;
      while (i < lines.length && lines[i].startsWith('|')) i++;
      const [head, , ...rows] = lines.slice(from, i).map(cells);
      out.push({ table: { head, rows } });
    } else if (line.startsWith('>')) {
      const from = i;
      while (i < lines.length && lines[i].startsWith('>')) i++;
      out.push({ note: blocks(lines.slice(from, i).map((l) => l.replace(/^>\s?/, ''))) });
    } else if (ITEM.test(line)) {
      const [, indent, , number] = ITEM.exec(line);
      const items = [];
      // An item goes on over every line that is indented further than its mark.
      while (i < lines.length) {
        const m = ITEM.exec(lines[i]);
        if (!m || m[1].length !== indent.length || !!m[3] !== !!number) break;
        const inside = [m[4]];
        const width = lines[i].length - m[4].length;
        for (i++; i < lines.length; i++) {
          const blank = !lines[i].trim();
          if (blank ? !/^\s/.test(lines[i + 1] || '') : lines[i].search(/\S/) <= indent.length) break;
          inside.push(lines[i].slice(Math.min(width, Math.max(0, lines[i].search(/\S/)))));
        }
        items.push(blocks(inside));
        while (i < lines.length && !lines[i].trim() && ITEM.exec(lines[i + 1] || '')?.[1].length === indent.length) i++;
      }
      out.push({ list: items, ordered: !!number });
    } else {
      const from = i++;
      while (i < lines.length && !begins(lines[i])) i++;
      out.push({ p: inline(lines.slice(from, i).map((l) => l.trim()).join(' ')) });
    }
  }
  return out;
}

/**
 * A page: { name, title, sections: [{ id, level, title, topics, blocks }] }. The first section is the
 * page itself, under its title.
 */
export function readPage(name, text) {
  const sections = [];
  const taken = new Map();
  let lines = [], fenced = false;
  const close = () => {
    const s = sections.at(-1);
    if (!s) return;
    s.topics = [...lines.join('\n').matchAll(/<!-- help\n([\s\S]*?)-->/g)].flatMap((m) => m[1].split('\n').map((t) => t.trim()).filter(Boolean));
    s.blocks = blocks(lines);
  };
  for (const line of text.split('\n')) {
    // The app makes the list of keys itself: the headings of the one in the file are not of the page.
    if (line.startsWith('```') || /^<!-- \/?keys -->/.test(line)) fenced = !fenced;
    const m = !fenced && /^(#{1,4})\s+(.*?)\s*$/.exec(line);
    if (!m) { lines.push(line); continue; }
    close();
    lines = [];
    const title = plain(inline(m[2]));
    const id = slug(title), again = taken.get(id) || 0;
    taken.set(id, again + 1);
    sections.push({ id: again ? `${id}-${again}` : id, level: m[1].length, title, topics: [], blocks: [] });
  }
  close();
  return { name, title: sections[0]?.title || name, sections };
}

/** All text of some blocks, for the search. */
export function textOf(list) {
  return list.map((b) => (b.p ? plain(b.p) : b.pre ? b.pre : b.note ? textOf(b.note) : b.list ? b.list.map(textOf).join(' ')
    : b.table ? [b.table.head, ...b.table.rows].map((r) => r.map(plain).join(' ')).join(' ') : '')).filter(Boolean).join(' ');
}

/** Every link in some blocks. */
export function linksIn(list) {
  const from = (parts) => parts.flatMap((p) => (typeof p === 'string' ? [] : p.to ? [p.to, ...from(p.link)] : from(p.strong || p.em || [])));
  return list.flatMap((b) => (b.p ? from(b.p) : b.note ? linksIn(b.note) : b.list ? b.list.flatMap(linksIn) : b.table ? [b.table.head, ...b.table.rows].flat().flatMap(from) : []));
}

/** Where a link leads from a page: { page, section }, or null for an address on the internet. */
export function target(to, page) {
  if (/^[a-z]+:/i.test(to)) return null;
  const [file, section = ''] = to.split('#');
  return { page: file ? file.replace(/^\.\//, '').replace(/\.md$/, '') : page, section: decodeURIComponent(section) };
}

/** Every topic with its place: Map 'tool/board/route' -> { page, section }. The first page that names it has it. */
export function topicsOf(pages) {
  const out = new Map();
  for (const p of pages) for (const s of p.sections) for (const t of s.topics) if (!out.has(t)) out.set(t, { page: p.name, section: s.id });
  return out;
}
