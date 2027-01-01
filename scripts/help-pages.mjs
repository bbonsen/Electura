// The pages of the help on the internet as text: Map path -> contents, for scripts/help-site.mjs.
//
// The words are those of docs/help, read by the same code as in the app. Here every page gets an address,
// a title, a description and real links, and can be read without JavaScript. Nothing in it comes from
// another site, and nothing keeps track of who reads.

import { KEY, readPage, target, textOf, plain } from '../ui/src/features/help/text.js';
import { makeIndex } from '../ui/src/features/help/search.js';

export const BASE = 'https://bbonsen.github.io/Electura/';
const REPO = 'https://github.com/bbonsen/Electura';

const esc = (s) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
const cut = (s, n) => (s.length <= n ? s : s.slice(0, n - 1).replace(/\s+\S*$/, '') + '…');
const fileOf = (name) => (name === 'README' ? 'index.html' : `${name}.html`);
/** A key for readers of every system. Cmd+Tab belongs to macOS, so there it is the Control key too. `Ctrl` by itself is in the text about this. */
export const siteKey = (key) => (/^Ctrl\+(Shift\+)?Tab$/.test(key) ? key : key.replace(/^Ctrl(?=\+)/, 'Ctrl/⌘'));

/** The pages in the order of README.md: [{ title, pages: [name] }]. */
export function contents(readme) {
  return readme.sections.slice(1).map((s) => ({
    title: s.title,
    pages: s.blocks.flatMap((b) => (b.list || []).map((item) => target(item[0].p.find((p) => p.to).to, 'README').page)),
  }));
}

/**
 * `made` is what scripts/help.mjs makes: { version, pages }. `places(topics)` says where things are in the
 * window and `named(topic)` what they are called (ui/src/features/help/places.js); `iconPath(icon)` gives the
 * drawing of an icon. `next`: these pages are of the version after the last one.
 */
export function helpPages({ version, pages: texts }, { places = () => [], named = () => '', iconPath = () => '', next = false } = {}) {
  // The list of keys is in its page already; the app, which makes its own, skips what is between the marks.
  const pages = Object.entries(texts).map(([name, text]) => readPage(name, text.replace(/^<!-- \/?keys -->$/gm, '')));
  const byName = new Map(pages.map((p) => [p.name, p]));
  const groups = contents(byName.get('README'));
  const order = ['README', ...groups.flatMap((g) => g.pages)];
  const label = next ? `newer than ${version}` : version;
  const files = new Map();

  for (const page of pages) {
    const words = (parts) => parts.map((p) => {
      if (typeof p === 'string') return esc(p);
      if (p.code) return KEY.test(p.code) ? `<kbd>${esc(siteKey(p.code))}</kbd>` : `<code>${esc(p.code)}</code>`;
      if (p.strong) return `<strong>${words(p.strong)}</strong>`;
      if (p.em) return `<em>${words(p.em)}</em>`;
      const to = target(p.to, page.name);
      if (to && !byName.has(to.page)) throw new Error(`${page.name}.md links to ${p.to}, which is no page of the help`);
      const href = !to ? p.to : (to.page === page.name && to.section ? '' : fileOf(to.page)) + (to.section ? `#${to.section}` : '');
      return `<a href="${esc(href)}">${words(p.link)}</a>`;
    }).join('');
    const row = (tag, cells) => `<tr>${cells.map((c) => `<${tag}>${words(c)}</${tag}>`).join('')}</tr>`;
    const block = (b) => {
      if (b.p) return `<p>${words(b.p)}</p>`;
      if (b.list) { const tag = b.ordered ? 'ol' : 'ul'; return `<${tag}>${b.list.map((item) => `<li>${item.length === 1 && item[0].p ? words(item[0].p) : item.map(block).join('')}</li>`).join('\n')}</${tag}>`; }
      if (b.table) return `<div class="help-table"><table><thead>${row('th', b.table.head)}</thead><tbody>${b.table.rows.map((r) => row('td', r)).join('\n')}</tbody></table></div>`;
      if (b.pre) return `<pre tabindex="0">${esc(b.pre)}</pre>`;
      if (b.note) return `<div class="help-note">${b.note.map(block).join('')}</div>`;
      if (b.version) return `<p><strong>${next ? `This help is of the version after ${esc(version)}.` : `This help is of version ${esc(version)}.`}</strong> The help in the app is always that of your own version.</p>`;
      throw new Error(`${page.name}.md has a part that the web pages cannot show: ${Object.keys(b)}`);
    };
    const where = (topics) => {
      const found = places(topics);
      return found.length ? `<div class="help-places">${found.map((x) => `<span>${x.icon ? `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${esc(iconPath(x.icon))}"/></svg>` : ''}${esc(x.text)}${x.keys.map((k) => ` <kbd>${esc(k)}</kbd>`).join('')}</span>`).join('')}</div>` : '';
    };
    const home = page.name === 'README';
    const section = (s, i) => {
      const tag = `h${Math.min(s.level, 4)}`;
      const head = i ? `<${tag}>${esc(s.title)} <a class="site-mark" href="#${esc(s.id)}" aria-label="Link to ${esc(s.title)}">#</a></${tag}>` : `<h1>${esc(home ? 'Electura help' : page.title)}</h1>`;
      // The contents are beside the page already, but with a line about each page they are worth reading.
      const picture = home && !i ? `<picture><source srcset="electura-dark.jpg" media="(prefers-color-scheme: dark)"><img src="electura-light.jpg" width="1280" height="800" alt="The board editor of Electura: layers and nets on the left, the board in the middle, its sizes and design rules on the right"></picture>` : '';
      return `<section id="${esc(s.id)}">${head}${where(s.topics)}\n${s.blocks.map(block).join('\n')}${picture}</section>`;
    };

    const file = fileOf(page.name), address = BASE + (home ? '' : file);
    const title = home ? 'Electura help: schematics, boards and fabrication files' : `${page.title} - Electura help`;
    const first = page.sections.flatMap((s) => s.blocks).find((b) => b.p);
    const about = cut(home ? 'How to draw a schematic and a circuit board with Electura, a free, open-source electronics CAD, and how to make the files a board house needs.' : first ? plain(first.p) : textOf(page.sections.flatMap((s) => s.blocks)), 160);
    const nav = `<a href="index.html"${home ? ' aria-current="page"' : ''}>All pages</a>\n` + groups.map((g) => `<h2>${esc(g.title)}</h2>\n${g.pages.map((n) => `<a href="${fileOf(n)}"${n === page.name ? ' aria-current="page"' : ''}>${esc(byName.get(n).title)}</a>`).join('\n')}`).join('\n');
    const inside = page.sections.slice(1).filter((s) => s.level === 2);
    const at = order.indexOf(page.name);
    const step = (n, rel, words) => (n ? `<a rel="${rel}" href="${fileOf(n)}"><span>${words}</span>${esc(n === 'README' ? 'All pages' : byName.get(n).title)}</a>` : '<span></span>');

    files.set(file, `<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>${esc(title)}</title>
  <meta name="description" content="${esc(about)}">
  <link rel="canonical" href="${address}">
  <meta property="og:type" content="article">
  <meta property="og:site_name" content="Electura help">
  <meta property="og:title" content="${esc(title)}">
  <meta property="og:description" content="${esc(about)}">
  <meta property="og:url" content="${address}">
  <meta name="color-scheme" content="light dark">
  <link rel="icon" href="favicon.png">
  <link rel="stylesheet" href="help.css">
  <link rel="stylesheet" href="site.css">
  <script type="module" src="site.js"></script>
</head>
<body>
<a class="site-skip" href="#page">To the text</a>
<header>
  <a class="site-name" href="index.html"><img src="favicon.png" alt="" width="22" height="22">Electura help <small>${esc(label)}</small></a>
  <div class="site-search" role="search" hidden><input type="search" placeholder="Search the help" autocomplete="off" spellcheck="false" aria-label="Search the help"></div>
  <nav aria-label="Electura"><a href="${REPO}/releases">Download</a><a href="${REPO}">GitHub</a></nav>
</header>
<div class="site-body">
  <details class="site-nav" open><summary>Contents</summary><nav aria-label="Pages of the help">${nav}</nav></details>
  <main id="page" tabindex="-1">
    <div class="help-hits" hidden></div>
    <article class="help-body">
${page.sections.map(section).join('\n')}
      <footer>
        <nav aria-label="Next and previous page">${at < 0 ? '' : step(order[at - 1], 'prev', 'Previous')}${at < 0 ? '' : step(order[at + 1], 'next', 'Next')}</nav>
        <p>Something wrong or missing? <a href="${REPO}/edit/main/docs/help/${page.name}.md">Change this page</a> or <a href="${REPO}/issues">tell us</a>.</p>
      </footer>
    </article>
  </main>
${inside.length > 2 ? `  <nav class="site-inside" aria-label="On this page"><h2>On this page</h2>${inside.map((s) => `<a href="#${esc(s.id)}">${esc(s.title)}</a>`).join('\n')}</nav>\n` : ''}</div>
</body>
</html>
`);
  }

  files.set('404.html', files.get('index.html')
    .replace(/<title>.*<\/title>/, '<title>No such page - Electura help</title>\n  <meta name="robots" content="noindex">\n  <base href="/Electura/">')
    .replace('<h1>Electura help</h1>', '<h1>This page is not there</h1>\n<p>It may have another name now. Search for it, or choose it below.</p>'));
  files.set('search.json', JSON.stringify(makeIndex(pages, named).map((e) => ({ ...e, page: fileOf(e.page) }))));
  files.set('sitemap.xml', `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${pages.map((p) => `  <url><loc>${BASE}${p.name === 'README' ? '' : fileOf(p.name)}</loc></url>`).join('\n')}
</urlset>
`);
  return files;
}
