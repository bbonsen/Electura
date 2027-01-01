// Just enough of a page to run the shell and the panels in Node: elements with children, classes,
// text and listeners. No layout and no style.

class ClassList {
  constructor(el) { this.el = el; }
  get list() { return this.el.className.split(/\s+/).filter(Boolean); }
  contains(c) { return this.list.includes(c); }
  add(...cs) { this.el.className = [...new Set([...this.list, ...cs])].join(' '); }
  remove(...cs) { this.el.className = this.list.filter((c) => !cs.includes(c)).join(' '); }
  toggle(c, on = !this.contains(c)) { if (on) this.add(c); else this.remove(c); return on; }
}

export class El {
  constructor(tag) { Object.assign(this, { tagName: tag.toUpperCase(), childNodes: [], parentNode: null, className: '', dataset: {}, style: {}, attributes: {}, listeners: {}, nodeType: 1, value: '' }); }
  get classList() { return new ClassList(this); }
  get children() { return this.childNodes.filter((n) => n instanceof El); }
  get parentElement() { return this.parentNode; }
  get isConnected() { return this === document.body || !!this.parentNode?.isConnected; }
  get id() { return this.attributes.id || ''; }
  set id(v) { this.attributes.id = v; }
  setAttribute(k, v) { if (k === 'class') this.className = v; else this.attributes[k] = String(v); }
  getAttribute(k) { return this.attributes[k] ?? null; }
  addEventListener(type, fn) { (this.listeners[type] ||= []).push(fn); }
  dispatch(type, event = {}) { for (const fn of this.listeners[type] || []) fn({ target: this, preventDefault() {}, stopPropagation() {}, ...event }); this['on' + type]?.({ target: this, ...event }); }
  click() { this.dispatch('click'); }
  append(...nodes) { for (const n of nodes) { const x = n instanceof El ? n : { text: String(n) }; x.parentNode?.removeChild?.(x); x.parentNode = this; this.childNodes.push(x); } }
  prepend(...nodes) { const rest = this.childNodes; this.childNodes = []; this.append(...nodes); this.childNodes.push(...rest); }
  removeChild(n) { this.childNodes = this.childNodes.filter((x) => x !== n); n.parentNode = null; }
  remove() { this.parentNode?.removeChild(this); }
  replaceWith(n) { const host = this.parentNode; n.parentNode?.removeChild(n); host.childNodes[host.childNodes.indexOf(this)] = n; n.parentNode = host; this.parentNode = null; }
  replaceChildren(...nodes) { for (const n of [...this.childNodes]) this.removeChild(n); this.append(...nodes); }
  get textContent() { return this.childNodes.map((n) => (n instanceof El ? n.textContent : n.text)).join(''); }
  set textContent(t) { this.replaceChildren(...(t === '' ? [] : [t])); }
  set innerHTML(t) { this.replaceChildren(); this.html = t; }
  get innerHTML() { return this.html || ''; }
  all() { return this.children.flatMap((c) => [c, ...c.all()]); }
  /** Selectors: 'tag', '#id', '.class', '[data-x="y"]' and these with a space between. */
  querySelectorAll(sel) {
    return sel.split(',').flatMap((one) => one.trim().split(/\s+/).reduce((from, part) => [...new Set(from.flatMap((el) => el.all().filter((x) => matches(x, part))))], [this]));
  }
  querySelector(sel) { return this.querySelectorAll(sel)[0] || null; }
  closest() { return null; }
  contains(x) { return x === this || this.all().includes(x); }
  scrollIntoView() {}
  focus() {}
  /** A canvas that measures text and takes every drawing call without painting. */
  getContext() { return new Proxy({ measureText: (t) => ({ width: String(t).length }), getTransform: () => ({ a: 1 }) }, { get: (own, key) => own[key] ?? (() => {}) }); }
  showModal() { this.open = true; }
  close() { this.open = false; this.dispatch('close'); }
}

function matches(el, part) {
  const [, tag = '', rest = ''] = /^([\w-]*)(.*)$/.exec(part);
  if (tag && el.tagName !== tag.toUpperCase()) return false;
  return [...rest.matchAll(/#([\w-]+)|\.([\w-]+)|\[([\w-]+)(?:="([^"]*)")?\]/g)].every(([, id, cls, attr, value]) => {
    if (id) return el.id === id;
    if (cls) return el.classList.contains(cls);
    const have = attr.startsWith('data-') ? el.dataset[attr.slice(5)] : attr === 'open' ? el.open || undefined : el.getAttribute(attr) ?? undefined;
    return value === undefined ? have !== undefined : have === value;
  });
}

/** Put a page with the elements of index.html that the shell uses in place. */
export function installPage() {
  const root = new El('html'), body = new El('body'), head = new El('head');
  const listeners = {};
  globalThis.document = {
    documentElement: root, body, head, activeElement: body,
    createElement: (t) => new El(t), createElementNS: (_, t) => new El(t), createTextNode: (t) => String(t),
    getElementById: (id) => body.querySelector('#' + id), querySelector: (s) => body.querySelector(s), querySelectorAll: (s) => body.querySelectorAll(s),
    addEventListener() {}, removeEventListener() {},
  };
  globalThis.window = globalThis.window || { addEventListener: (t, fn) => { (listeners[t] ||= []).push(fn); }, devicePixelRatio: 1 };
  // No frame ever comes, as in a window that is covered.
  globalThis.requestAnimationFrame = () => 0;
  globalThis.cancelAnimationFrame = () => {};
  // Style sheets count as loaded as soon as they are in the page.
  const append = head.append.bind(head);
  head.append = (...links) => { append(...links); for (const l of links) setTimeout(() => l.onload?.()); };
  for (const id of ['menus', 'left', 'toolbar', 'tool-options', 'hint', 'jobs', 'right-tabs', 'right-body', 'issues', 'issues-head', 'issues-list', 'check-badge', 'menu', 'toast']) {
    const el = new El('div');
    el.id = id;
    body.append(el);
  }
  return { body, head, key: (e) => { let used = false; for (const fn of listeners.keydown || []) fn({ key: '', preventDefault() { used = true; }, ...e }); return used; } };
}
