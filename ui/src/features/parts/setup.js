// The dialog for the user's own key to a supplier: how to get one, where it is kept, for which country
// and currency prices are asked, and what the terms of the supplier ask of the user.

import { h, fail, toast } from '../../ui.js';
import { helpButton } from '../../shell.js';
import { isDesktop, confirm } from '../../platform.js';
import { sourceById, settings, change, hasKey, setKey, deleteKey, keyKept } from '../../suppliers.js';

const address = (url) => (isDesktop ? h('span', { class: 'web' }, url) : h('a', { class: 'web', href: url, target: '_blank', rel: 'noopener noreferrer' }, url));

/** Show the dialog for the source `id`; `done()` is called when it closes after a change. */
export async function openSetup(dialog, id, done = () => {}) {
  const s = sourceById(id);
  let changed = false;
  let present = false;
  let left = false;
  // The event comes late: by then the dialog may be open again, for another source.
  const leave = () => {
    if (left) return;
    left = true;
    for (const i of Object.values(inputs)) i.value = '';
    dialog.close();
    if (changed) done();
  };
  dialog.onclose = () => { if (!dialog.open) leave(); };

  const inputs = Object.fromEntries(s.key.map((f) => [f.name, h('input', { id: `supplier-${f.name}`, type: 'password', autocomplete: 'off', spellcheck: false, onkeydown: (e) => { if (e.key === 'Enter') void save(); } })]));
  const state = h('p', { class: 'small-print muted', role: 'status' });
  const remove = h('button', { onclick: () => void forget() }, 'Delete the key');
  const problem = h('p', { class: 'problem', role: 'alert' });

  const show = () => {
    state.textContent = present ? `There is a key for ${s.name}, kept ${keyKept}.` : `There is no key for ${s.name} yet. It will be kept ${keyKept}.`;
    remove.hidden = !present;
    for (const i of Object.values(inputs)) i.placeholder = present ? 'Saved. Type to replace it' : '';
  };

  async function save() {
    const fields = Object.fromEntries(Object.entries(inputs).map(([name, i]) => [name, i.value]));
    problem.textContent = '';
    if (present && !Object.values(fields).some((v) => v.trim())) return leave();
    try {
      await setKey(id, fields);
    } catch (err) {
      problem.textContent = String(err?.message || err);
      return;
    }
    changed = true;
    leave();
    toast(`The key for ${s.name} is saved.`);
  }

  async function forget() {
    if (!await confirm(`Delete the key for ${s.name}?`)) return;
    try {
      await deleteKey(id);
      present = false;
      changed = true;
      show();
    } catch (err) { fail(err); }
  }

  const code = (name, label, length, hint, empty) => {
    const input = h('input', { id: `supplier-${name}`, value: settings()[name], maxLength: length, placeholder: empty, spellcheck: false, onchange: () => {
      const v = input.value.trim().toUpperCase();
      if (v && !new RegExp(`^[A-Z]{${length}}$`).test(v)) { problem.textContent = `${label}: ${length} letters, such as ${hint}.`; return; }
      problem.textContent = '';
      input.value = v;
      changed = true;
      change({ [name]: v });
    } });
    return h('div', { class: 'field' }, h('label', { htmlFor: input.id }, label), input);
  };

  dialog.replaceChildren(
    h('div', { class: 'dialog-head' }, h('strong', {}, `Your key for ${s.name}`), h('span', { class: 'spacer' }), h('button', { onclick: leave }, 'Close')),
    h('div', { class: 'key-body' },
      h('p', {}, `${s.name} answers searches only with a key of your own. It is free.`),
      h('ol', {}, s.steps.map((t) => h('li', {}, t))),
      h('p', {}, 'Begin at ', address(s.keyPage)),
      h('div', { class: 'fields' }, s.key.map((f) => h('div', { class: 'field' }, h('label', { htmlFor: `supplier-${f.name}` }, f.label), inputs[f.name]))),
      state,
      h('p', { class: 'small-print muted' }, `It is sent to ${new URL(s.access.origin).host} only, and is in no project file. ${s.perDay ? `${s.name} allows ${s.perDay.toLocaleString()} requests a day.` : ''}`),
      s.place ? h('div', { class: 'fields' }, h('div', { class: 'section-title' }, 'Prices for'), code('country', 'Country', 2, 'NL', 'Two letters, such as NL'), code('currency', 'Currency', 3, 'EUR', 'That of the country')) : null,
      h('div', { class: 'section-title' }, 'Terms'), h('p', { class: 'small-print' }, `${s.terms} `, address(s.termsPage)),
      problem),
    h('div', { class: 'dialog-foot' }, helpButton('dialog/supplier-key'), remove, h('span', { class: 'spacer' }), h('button', { class: 'primary', onclick: () => void save() }, 'Save the key')),
  );
  show();
  try { present = await hasKey(id); } catch (err) { problem.textContent = String(err?.message || err); }
  show();
}
