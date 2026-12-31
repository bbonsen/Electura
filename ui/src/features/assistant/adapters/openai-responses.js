// OpenAI's Responses API. Its newer models use tools only through this one.

import { own, readArgs } from './shared.js';

function input(turns, from) {
  return turns.flatMap((t) => {
    if (t.role === 'user') {
      return [{ role: 'user', content: t.pictures?.length ? [...t.pictures.map((p) => ({ type: 'input_image', image_url: `data:${p.type};base64,${p.data}` })), { type: 'input_text', text: t.text }] : t.text }];
    }
    if (t.role === 'tools') return t.results.map((r) => ({ type: 'function_call_output', call_id: r.id, output: r.error ? `Error: ${r.text}` : r.text }));
    return own(t, from) || [
      ...(t.text ? [{ role: 'assistant', content: t.text }] : []),
      ...t.calls.map((c) => ({ type: 'function_call', call_id: c.id, name: c.name, arguments: JSON.stringify(c.args) })),
    ];
  });
}

function reader({ onText }) {
  const items = [];
  let refusal = '';
  let response = null;
  return {
    event(text) {
      if (text === '[DONE]') return;
      const e = JSON.parse(text);
      if (e.type === 'response.output_text.delta') onText(e.delta);
      else if (e.type === 'response.refusal.delta') refusal += e.delta;
      else if (e.type === 'response.output_item.done') items[e.output_index ?? items.length] = e.item;
      else if (e.type === 'response.completed' || e.type === 'response.incomplete') response = e.response;
      else if (e.type === 'response.failed') throw new Error(e.response?.error?.message || 'The service reported an error.');
      else if (e.type === 'error') throw new Error(e.message || e.error?.message || 'The service reported an error.');
    },
    result() {
      const raw = response?.output?.length ? response.output : items.filter(Boolean);
      const calls = raw.filter((i) => i.type === 'function_call').map((i) => ({ id: i.call_id, name: i.name, ...readArgs(i.arguments) }));
      const parts = raw.filter((i) => i.type === 'message').flatMap((i) => i.content || []);
      const why = response?.incomplete_details?.reason;
      let stop = calls.length ? 'tools' : 'end';
      if (!response) stop = 'failed';
      else if (why) stop = why === 'content_filter' ? 'refused' : why === 'max_output_tokens' ? 'length' : 'failed';
      else if (refusal) stop = 'refused';
      return {
        text: parts.filter((p) => p.type === 'output_text').map((p) => p.text).join(''), calls, stop,
        note: refusal || (!response ? 'The reply broke off.' : stop === 'failed' ? `The reply ended with "${why}".` : ''),
        usage: { input: response?.usage?.input_tokens || 0, output: response?.usage?.output_tokens || 0 }, raw,
      };
    },
  };
}

export const responses = {
  name: 'OpenAI Responses',
  auth: 'bearer',
  models: '/models',
  headers: {},
  readModels: (json) => (json.data || []).map((m) => ({ id: m.id, name: m.id })),
  request: ({ model, system, turns, tools, from, relax }) => ({
    path: '/responses',
    headers: {},
    body: {
      model,
      instructions: system,
      input: input(turns, from),
      tools: tools.map((t) => ({ type: 'function', name: t.name, description: t.description, parameters: t.schema, strict: false })),
      stream: true,
      // Nothing is kept there between requests, so the model's reasoning comes back with the reply.
      store: false,
      ...(relax.has('encrypted reasoning') ? {} : { include: ['reasoning.encrypted_content'] }),
    },
  }),
  reader,
  // Models that do not reason refuse this.
  relax: (status, message) => (status === 400 && /encrypted/i.test(message) ? 'encrypted reasoning' : null),
};
