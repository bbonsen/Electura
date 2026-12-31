// The Chat Completions API of OpenAI, which most other services and local programs speak too.

import { own, readArgs } from './shared.js';

function messages(system, turns, from) {
  return [{ role: 'system', content: system }, ...turns.flatMap((t) => {
    if (t.role === 'user') {
      return [{ role: 'user', content: t.pictures?.length ? [...t.pictures.map((p) => ({ type: 'image_url', image_url: { url: `data:${p.type};base64,${p.data}` } })), { type: 'text', text: t.text }] : t.text }];
    }
    if (t.role === 'tools') return t.results.map((r) => ({ role: 'tool', tool_call_id: r.id, content: r.error ? `Error: ${r.text}` : r.text }));
    const calls = t.calls.map((c) => ({ id: c.id, type: 'function', function: { name: c.name, arguments: JSON.stringify(c.args) } }));
    return [{ role: 'assistant', content: t.text || (calls.length ? null : ''), ...(calls.length ? { tool_calls: calls } : {}), ...own(t, from) }];
  })];
}

let made = 0;

function reader({ onText }) {
  const calls = [];
  const usage = { input: 0, output: 0 };
  /** What some services want back with the next request: the model's reasoning. */
  const raw = {};
  let text = '';
  let refusal = '';
  let finish = null;
  return {
    event(data) {
      if (data === '[DONE]') return;
      const e = JSON.parse(data);
      if (e.error) throw new Error(e.error.message || String(e.error));
      if (e.usage) Object.assign(usage, { input: e.usage.prompt_tokens || 0, output: e.usage.completion_tokens || 0 });
      const choice = e.choices?.[0];
      if (!choice) return;
      const d = choice.delta || choice.message || {};
      if (d.content) { text += d.content; onText(d.content); }
      if (d.refusal) refusal += d.refusal;
      if (d.reasoning_content) raw.reasoning_content = (raw.reasoning_content || '') + d.reasoning_content;
      if (d.reasoning_details) (raw.reasoning_details ||= []).push(...d.reasoning_details);
      for (const c of d.tool_calls || []) {
        // A program that leaves the index out sends each call in one piece.
        const slot = c.index ?? calls.length;
        const at = (calls[slot] ||= { id: '', name: '', text: '' });
        if (c.id) at.id = c.id;
        if (c.function?.name) at.name = c.function.name;
        const args = c.function?.arguments;
        if (args && typeof args === 'object') at.text = args;
        else if (args) at.text += args;
      }
      finish = choice.finish_reason || finish;
    },
    result() {
      const list = calls.filter(Boolean).map((c) => ({ id: c.id || `call_${Date.now().toString(36)}_${++made}`, name: c.name, ...readArgs(c.text) }));
      // Some programs say 'stop' after a call.
      let stop = { length: 'length', content_filter: 'refused' }[finish] || (list.length ? 'tools' : 'end');
      if (!finish) stop = 'failed';
      else if (refusal) stop = 'refused';
      return { text, calls: list, stop, note: refusal || (stop === 'failed' ? 'The reply broke off.' : ''), usage, raw: Object.keys(raw).length ? raw : null };
    },
  };
}

export const chat = {
  name: 'OpenAI Chat Completions',
  auth: 'bearer',
  models: '/models',
  headers: {},
  readModels: (json) => (json.data || json.models || []).map((m) => ({
    id: m.id || m.name, name: m.name || m.id, context: m.context_length,
    ...(Array.isArray(m.supported_parameters) ? { tools: m.supported_parameters.includes('tools') } : {}),
  })),
  request: ({ model, system, turns, tools, from, relax }) => ({
    path: '/chat/completions',
    headers: {},
    body: {
      model,
      messages: messages(system, turns, from),
      tools: tools.map((t) => ({ type: 'function', function: { name: t.name, description: t.description, parameters: t.schema } })),
      stream: true,
      ...(relax.has('usage') ? {} : { stream_options: { include_usage: true } }),
    },
  }),
  reader,
  relax: (status, message) => (status >= 400 && status < 500 && /stream_options|include_usage/i.test(message) ? 'usage' : null),
};
