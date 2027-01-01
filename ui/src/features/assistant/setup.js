// The dialog where the user chooses a service, reads what is sent to it, enters a key and picks a
// model. The first request to a service, for its list of models, is made after the user has agreed.

import { h, fail } from '../../ui.js';
import { helpButton } from '../../shell.js';
import { isDesktop, confirm } from '../../platform.js';
import { ADAPTERS } from './adapters/index.js';
import { PRESETS, presetOf, isLocal, originOf, checkUrl, currentService, lastUsed, useService, agree, agreed, disagree, disclosure } from './services.js';
import { allowService, setKey, hasKey, deleteKey, forgetService, listModels, keyKept } from './transport.js';

const field = (label, control, id) => { control.id = id; return h('div', { class: 'field' }, h('label', { htmlFor: id }, label), control); };

/** Build the dialog; `done()` is called when the service in use may have changed. */
export function mountSetup(dialog, done) {
  /** What the dialog shows: { preset, url, adapter, model, models, key, busy, problem }. */
  let st = null;
  const body = h('div', { class: 'setup-body' });
  const foot = h('div', { class: 'dialog-foot' });
  dialog.append(
    h('div', { class: 'dialog-head' }, h('strong', {}, 'Service and model for the assistant'), h('span', { class: 'grow' }), h('button', { class: 'plain', onclick: () => dialog.close() }, 'Close'), helpButton('dialog/assistant-setup')),
    body, foot,
  );
  dialog.addEventListener('close', done);

  const service = () => ({ preset: st.preset, name: st.preset === 'other' ? new URL(st.url).host : presetOf(st.preset).name, url: checkUrl(st.url), adapter: st.adapter, model: st.model });

  async function choose(id) {
    const p = presetOf(id);
    const now = currentService();
    const last = now?.preset === id ? now : lastUsed(id);
    st = { preset: id, url: last?.url || p?.url || '', adapter: last?.adapter || p?.adapter, model: last?.model || '', models: null, key: false, busy: false, problem: '' };
    await look();
  }

  /** See whether there is a key, and get the models of a service that was agreed to before. */
  async function look() {
    const mine = st;
    draw();
    if (!mine.url) return;
    try {
      mine.key = await hasKey(checkUrl(mine.url));
    } catch (err) {
      mine.problem = String(err.message || err);
    }
    if (st !== mine) return;
    draw();
    if (agreed(mine.url) && (mine.key || isLocal(mine.url))) await models();
  }

  async function models() {
    const mine = st;
    Object.assign(mine, { busy: true, problem: '', models: null });
    draw();
    try {
      mine.models = await listModels(service());
      if (!mine.models.length) mine.problem = 'The service answers, but offers no model.';
    } catch (err) {
      mine.problem = String(err.message || err);
    }
    mine.busy = false;
    if (st === mine) draw();
  }

  async function connect(keyInput) {
    const key = keyInput.value;
    keyInput.value = '';
    try {
      st.url = checkUrl(st.url);
      if (!await allowService(st.url)) return;
      agree(st.url);
      if (key.trim()) { await setKey(st.url, key); st.key = true; }
      await models();
    } catch (err) {
      st.problem = String(err.message || err);
      draw();
    }
  }

  function use() {
    const m = st.models?.find((x) => x.id === st.model);
    useService({ ...service(), output: m?.output });
    dialog.close();
  }

  async function forget() {
    if (!await confirm(`Delete the key for ${originOf(st.url)} and take back your permission?`)) return;
    try {
      await forgetService(st.url);
      disagree(st.url);
      await choose(st.preset);
    } catch (err) { fail(err); }
  }

  function draw() {
    const p = presetOf(st.preset);
    const select = h('select', { onchange: () => void choose(select.value) },
      h('option', { value: '', disabled: true, selected: !p }, 'Choose one'),
      PRESETS.map((x) => h('option', { value: x.id, selected: x.id === st.preset }, x.local ? `${x.name} (on this computer)` : x.name)));
    const rows = [field('Service', select, 'assistant-service')];
    foot.replaceChildren();
    if (!p) return void body.replaceChildren(h('div', { class: 'fields' }, rows), h('p', { class: 'muted' }, 'The assistant works with a service on the internet, with your own account there, or with a model on this computer. Nothing is sent before you have chosen one and agreed.'));

    let valid = null;
    try { valid = checkUrl(st.url); } catch { /* the button says so */ }
    const known = !!valid && agreed(valid);
    const cloud = !p.local && !p.other;
    const url = h('input', { value: st.url, readOnly: cloud, spellcheck: false, placeholder: 'https://…/v1', onchange: () => { Object.assign(st, { url: url.value, models: null, key: false, problem: '' }); void look(); } });
    rows.push(field('Address', url, 'assistant-url'));
    if (p.other) {
      const kind = h('select', { onchange: () => { st.adapter = kind.value; st.models = null; draw(); } }, Object.entries(ADAPTERS).map(([id, a]) => h('option', { value: id, selected: id === st.adapter }, a.name)));
      rows.push(field('Protocol', kind, 'assistant-protocol'));
    }
    const key = h('input', { type: 'password', autocomplete: 'off', spellcheck: false, placeholder: st.key ? 'Saved. Type to replace it' : cloud ? 'Your key for this service' : 'Only if it needs one' });
    rows.push(field('Key', key, 'assistant-key'));
    const notes = [h('p', { class: 'muted small-print' }, `The key is kept ${keyKept}. It is sent to this address only.`,
      st.key ? h('button', { class: 'small', onclick: async () => { try { await deleteKey(valid); st.key = false; st.models = null; draw(); } catch (err) { fail(err); } } }, 'Delete the key') : null)];
    if (p.hint && (p.id !== 'openai' || !isDesktop)) notes.push(h('p', { class: 'muted small-print' }, p.hint));
    const facts = valid ? h('dl', { class: 'disclosure' }, disclosure(valid).flatMap(([what, text]) => [h('dt', {}, what), h('dd', {}, text)])) : null;

    const parts = [h('div', { class: 'fields' }, rows), ...notes, facts && h('div', { class: 'section-title' }, 'What is sent where'), facts];
    if (st.busy) parts.push(h('p', { class: 'muted' }, 'Asking for the models…'));
    if (st.problem) parts.push(h('p', { class: 'problem', role: 'alert' }, st.problem));
    if (known && !st.busy && (st.models || st.problem)) {
      const list = st.models || [];
      const wanted = list.length && !list.some((m) => m.id === st.model) ? '' : st.model;
      const model = list.length
        ? h('select', { onchange: () => { st.model = model.value; draw(); } }, h('option', { value: '', disabled: true, selected: !wanted }, 'Choose one'),
          list.map((m) => h('option', { value: m.id, selected: m.id === wanted }, m.name)))
        : h('input', { value: st.model, spellcheck: false, placeholder: 'Name of the model', oninput: () => { st.model = model.value.trim(); go.disabled = !st.model; } });
      st.model = wanted;
      parts.push(h('div', { class: 'fields' }, field('Model', model, 'assistant-model')));
      const chosen = list.find((m) => m.id === wanted);
      if (chosen?.context && chosen.context < 16000) parts.push(h('p', { class: 'problem' }, `This model takes ${chosen.context.toLocaleString('en')} tokens at a time. That is little for a design.`));
    }
    body.replaceChildren(...parts.filter(Boolean));

    const go = h('button', { class: 'primary', disabled: !st.model, onclick: use }, 'Use this model');
    const again = known && (st.models || st.problem);
    foot.append(known ? h('button', { onclick: forget }, 'Forget this service') : '', h('span', { class: 'grow' }),
      h('button', { class: again ? 'outline' : 'primary', disabled: !valid || st.busy, onclick: () => void connect(key) }, known ? 'Connect again' : 'Agree and connect'), again ? go : '');
    key.addEventListener('keydown', (e) => { if (e.key === 'Enter' && valid && !st.busy) void connect(key); });
  }

  return () => void choose(currentService()?.preset || '');
}
