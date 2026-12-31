// Anthropic's Messages API.

import { own, readArgs } from './shared.js';

const VERSION = '2026-10-21';
/** Room for one reply, when the list of models does not say what the model can do. */
const OUTPUT = 16000;

function messages(turns, from) {
  return turns.map((t) => {
    if (t.role === 'user') {
      return { role: 'user', content: t.pictures?.length ? [...t.pictures.map((p) => ({ type: 'image', source: { type: 'base64', media_type: p.type, data: p.data } })), { type: 'text', text: t.text }] : t.text };
    }
    if (t.role === 'tools') {
      return { role: 'user', content: t.results.map((r) => ({ type: 'tool_result', tool_use_id: r.id, content: r.text, ...(r.error ? { is_error: true } : {}) })) };
    }
    return { role: 'assistant', content: own(t, from) || [
      ...(t.text ? [{ type: 'text', text: t.text }] : []),
      ...t.calls.map((c) => ({ type: 'tool_use', id: c.id, name: c.name, input: c.args })),
    ] };
  });
}

function reader({ onText }) {
  const blocks = [];
  const usage = { input: 0, output: 0 };
  let stop = '';
  let details = null;
  let finished = false;
  const count = (u) => {
    if (!u) return;
    if (u.input_tokens != null) usage.input = u.input_tokens + (u.cache_read_input_tokens || 0) + (u.cache_creation_input_tokens || 0);
    if (u.output_tokens != null) usage.output = u.output_tokens;
  };
  return {
    event(text) {
      const e = JSON.parse(text);
      if (e.type === 'message_start') count(e.message?.usage);
      else if (e.type === 'content_block_start') {
        blocks[e.index] = { ...e.content_block };
        if (e.content_block.type === 'text' && e.content_block.text) onText(e.content_block.text);
      } else if (e.type === 'content_block_delta') {
        const b = blocks[e.index], d = e.delta;
        if (d.type === 'text_delta') { b.text += d.text; onText(d.text); }
        else if (d.type === 'input_json_delta') b.json = (b.json || '') + d.partial_json;
        else if (d.type === 'thinking_delta') b.thinking = (b.thinking || '') + d.thinking;
        else if (d.type === 'signature_delta') b.signature = (b.signature || '') + d.signature;
        else if (d.type === 'citations_delta') (b.citations ||= []).push(d.citation);
      } else if (e.type === 'content_block_stop') {
        const b = blocks[e.index];
        if (b?.json != null) { Object.assign(b, { input: readArgs(b.json).args, broken: readArgs(b.json).error }); delete b.json; }
      } else if (e.type === 'message_delta') {
        stop = e.delta?.stop_reason || stop;
        details = e.delta?.stop_details || details;
        count(e.usage);
      } else if (e.type === 'message_stop') finished = true;
      else if (e.type === 'error') throw new Error(e.error?.message || 'The service reported an error.');
    },
    result() {
      const calls = blocks.filter((b) => b?.type === 'tool_use').map((b) => ({ id: b.id, name: b.name, args: b.input || {}, ...(b.broken ? { error: b.broken } : {}) }));
      const raw = blocks.filter(Boolean).map(({ broken, ...b }) => b);
      const kind = { end_turn: 'end', stop_sequence: 'end', tool_use: 'tools', max_tokens: 'length', model_context_window_exceeded: 'length', refusal: 'refused' }[stop] || 'failed';
      const note = kind === 'refused' ? details?.explanation || '' : kind === 'failed' ? (finished ? `The reply ended with "${stop}".` : 'The reply broke off.') : '';
      return { text: blocks.filter((b) => b?.type === 'text').map((b) => b.text).join(''), calls, stop: finished ? kind : 'failed', note, usage, raw };
    },
  };
}

export const anthropic = {
  name: 'Anthropic Messages',
  auth: 'api-key',
  models: '/models?limit=1000',
  headers: { 'anthropic-version': VERSION },
  readModels: (json) => (json.data || []).map((m) => ({ id: m.id, name: m.display_name || m.id, context: m.max_input_tokens, output: m.max_tokens })),
  request: ({ model, output, system, turns, tools, from }) => ({
    path: '/messages',
    headers: { 'anthropic-version': VERSION },
    body: {
      model,
      max_tokens: Math.min(output || OUTPUT, 32000),
      stream: true,
      // The long part, tools and earlier turns, is the same in every request: let the service keep it.
      cache_control: { type: 'ephemeral' },
      system,
      tools: tools.map((t) => ({ name: t.name, description: t.description, input_schema: t.schema })),
      messages: messages(turns, from),
    },
  }),
  reader,
  relax: () => null,
};
