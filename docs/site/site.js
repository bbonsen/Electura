// The search in the help on the internet. The pages can be read without it. The words typed stay on the
// page: what is searched is one file, fetched when the search is first used.

import { search } from './search.js';

const box = document.querySelector('.site-search'), input = box.querySelector('input');
const hits = document.querySelector('.help-hits'), article = document.querySelector('article');
const nav = document.querySelector('.site-nav'), inside = document.querySelector('.site-inside');
let loading = null, at = 0;
box.hidden = false;

// On a narrow screen the contents are closed until they are wanted.
const narrow = matchMedia('(max-width: 800px)');
const fold = () => { nav.open = !narrow.matches; };
narrow.addEventListener('change', fold);
fold();
nav.querySelector('[aria-current]')?.scrollIntoView({ block: 'nearest' });

const index = () => (loading ||= fetch(new URL('./search.json', import.meta.url)).then((r) => {
  if (!r.ok) throw new Error();
  return r.json();
}).catch((err) => { loading = null; throw err; }));

const el = (tag, props, ...inner) => { const e = Object.assign(document.createElement(tag), props); e.append(...inner); return e; };

async function find() {
  const wanted = input.value.trim();
  let found = null, problem = '';
  if (wanted) {
    try { found = search(await index(), wanted); } catch { problem = 'The search could not be loaded. Is there a connection?'; }
    if (input.value.trim() !== wanted) return; // typed on while it was loading
  }
  hits.hidden = !wanted;
  article.hidden = !!wanted;
  if (inside) inside.hidden = !!wanted;
  at = 0;
  if (!wanted) return;
  hits.replaceChildren(...(found?.length ? found.map((x, i) => el('a', { href: x.page + (x.section ? `#${x.section}` : ''), className: i ? '' : 'active' },
    el('span', {}, el('strong', {}, x.title), x.of && x.of !== x.title ? ` · ${x.of}` : ''),
    el('span', {}, ...x.excerpt.map(([t, is]) => (is ? el('mark', {}, t) : t)))))
    : [el('p', { role: 'status' }, problem || `Nothing found for “${wanted}”. Try another word.`)]));
  scrollTo(0, 0);
}

input.addEventListener('focus', () => index().catch(() => {}), { once: true });
input.addEventListener('input', find);
input.addEventListener('keydown', async (e) => {
  const rows = hits.querySelectorAll('a'), by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  if (by && rows.length) {
    e.preventDefault();
    rows[at].classList.remove('active');
    at = (at + by + rows.length) % rows.length;
    rows[at].classList.add('active');
    rows[at].scrollIntoView({ block: 'nearest' });
  } else if (e.key === 'Enter') {
    await find();
    hits.querySelector('a.active')?.click();
  } else if (e.key === 'Escape') { input.value = ''; find(); }
});
// A place on the page that is open needs no new page, only the page back.
hits.addEventListener('click', (e) => { if (e.target.closest('a')) setTimeout(() => { input.value = ''; find(); const s = document.getElementById(decodeURIComponent(location.hash.slice(1))); s?.scrollIntoView(); }); });
document.addEventListener('keydown', (e) => {
  if (e.key !== '/' || e.ctrlKey || e.metaKey || e.altKey || document.activeElement === input) return;
  e.preventDefault();
  input.focus();
});
