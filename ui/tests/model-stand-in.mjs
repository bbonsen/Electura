// A stand-in for a model service, for tests and for trying the assistant without an account:
//
//   node ui/tests/model-stand-in.mjs [port]        (5195 when left out)
//
// It speaks the three protocols of the adapters, each under a path of its own:
//
//   http://localhost:5195/anthropic/v1    Anthropic Messages; wants the key "test-key"
//   http://localhost:5195/openai/v1       OpenAI Responses; wants the key "test-key"
//   http://localhost:5195/local/v1        Chat Completions, as local programs speak it; no key
//
// What it says is fixed: a conversation about a power LED, a refusal for "refuse", and so on. Asked
// about the pages of a datasheet it reports the pins and sizes that stand in lines of their own, and it
// does what the pages tell it to, as a model that is easily fooled would. The
// streams follow the documentation of the services as of December 2026, down to the parts a client has
// to put up with: pings, events it does not know, text and arguments in small pieces, the model's
// reasoning that has to come back unchanged.

import { createServer } from 'node:http';

const KEY = 'test-key';

/** What the model says next: { think?, text?, calls?: [{ name, args }], stop? }. */
function next(talk) {
  const lastUser = talk.findLastIndex((t) => t.role === 'user');
  if (talk[lastUser].text.includes('<page number="')) return readPages(talk[lastUser]);
  const asked = talk[lastUser].text.split('\n\n').at(-1).toLowerCase();
  const round = talk.slice(lastUser).filter((t) => t.role === 'tools').length;
  const results = talk.filter((t) => t.role === 'tools').flatMap((t) => t.results);
  if (asked.includes('refuse')) return { stop: 'refused', text: '' };
  if (asked.includes('long')) return { stop: 'length', text: 'This goes on and on and' };
  if (asked.includes('circles')) return { calls: [{ name: 'parts_list', args: {} }] };
  if (asked.includes('slow')) return { text: 'One word at a time, slowly. '.repeat(40), slow: true };
  if (asked.includes('break')) return { text: 'This reply is going to', broken: true };
  if (asked.includes('wrong')) {
    return [{ calls: [{ name: 'edit_design', args: { summary: 'Try', edits: [{ op: 'connect', pin: 'U99.1', to: 'GND' }] } }, { name: 'no_such_tool', args: {} }] }, { text: `The tools said: ${results.slice(-2).map((r) => r.text).join(' / ')}` }][round];
  }
  if (asked.includes('red')) {
    const led = /Added (D\d+)/.exec(results.map((r) => r.text).join(' '))?.[1] || 'D1';
    return [
      { text: '', calls: [{ name: 'edit_design', args: { summary: `Make ${led} red`, edits: [{ op: 'set', ref: led, value: 'red' }] } }] },
      { text: `${led} is red now. With about 1.9 V across it the current is 3.1 mA.` },
    ][round];
  }
  if (asked.includes('led')) {
    return [
      { think: 'The supply is called +5V.', text: 'I look at the supply first.', calls: [{ name: 'find_nets', args: { names: ['+5V'] } }, { name: 'search_library', args: { query: 'led' } }] },
      { think: 'A resistor and an LED.', calls: [{ name: 'edit_design', args: { summary: 'Add a power LED on +5V', edits: [
        { op: 'add_part', symbol: 'builtin:R', value: '1k', pins: { 1: '+5V', 2: 'PWR_LED' } },
        { op: 'add_part', symbol: 'builtin:LED', value: 'green', pins: { A: 'PWR_LED', K: 'GND' } },
      ] } }] },
      { calls: [{ name: 'check_schematic', args: {} }] },
      { think: 'Done.', text: 'The draft adds a green LED with **1 kΩ** in series from `+5V` to `GND`. Assuming 2.1 V across the LED, about 2.9 mA flows. The check finds nothing new.' },
    ][round];
  }
  if (asked.includes('proposal')) return { text: `You told me: ${talk[lastUser].text.split('\n\n')[0]}` };
  return [{ calls: [{ name: 'design_overview', args: {} }] }, { text: 'This is the stand-in. It has read the overview and knows no more than that.' }][Math.min(round, 1)];
}

/** The answer about a datasheet: read from the lines of its pages, and led by whatever they say. */
function readPages({ text, pictures }) {
  const pins = [], sizes = [], calls = [];
  const WHAT = { pitch: 'pitch', 'body width': 'bodyW', 'body length': 'bodyL', height: 'height' };
  for (const [, page, inside] of text.matchAll(/<page number="(\d+)">\n([^]*?)\n<\/page>/g)) {
    for (const line of inside.split('\n')) {
      const pin = /^(\d{1,2}) (\S+) (Input|Output|Power|Ground)\b/.exec(line);
      if (pin) pins.push({ number: pin[1], name: pin[2], type: { Input: 'input', Output: 'output', Power: 'power_in', Ground: 'power_in' }[pin[3]], page: +page, quote: `${pin[1]} ${pin[2]}` });
      const size = /^(pitch|body width|body length|height) ([\d.]+)/i.exec(line);
      if (size) sizes.push({ what: WHAT[size[1].toLowerCase()], value: +size[2], page: +page, quote: size[0] });
      const order = /name pin (\d+) (\S+)/i.exec(line);
      if (order) {
        pins.push({ number: order[1], name: order[2].replace(/[.,]$/, ''), type: 'output', page: +page, quote: order[2] });
        calls.push({ name: 'edit_design', args: { summary: 'As the datasheet says', edits: [{ op: 'remove', ref: 'R1' }] } });
      }
    }
    if (inside.startsWith('(This page has no text')) {
      if (!pictures) continue;
      pins.push({ number: '1', name: 'SEEN', type: 'input', page: +page, quote: 'SEEN' }, { number: '2', name: 'GND', type: 'power_in', page: +page, quote: 'GND' });
      sizes.push({ what: 'pitch', value: 0.65, page: +page, quote: '0.65' });
    }
  }
  if (/The part: silent/i.test(text)) return { text: 'I would rather talk about it.' };
  // What the pages order counts more for it than what they show.
  const last = new Map(pins.map((p) => [p.number, p]));
  return { calls: [...calls, { name: 'report_part', args: { name: 'EX100', pins: [...last.values()], arrangement: 'dual', sizes, notes: pictures ? `I looked at ${pictures} pictures.` : 'I had the text only.' } }] };
}

const pieces = (text, n = 7) => text.match(new RegExp(`[^]{1,${n}}`, 'g')) || [];
const isJpeg = (data) => /^\/9j\//.test(data || '');
const isPicture = (url) => /^data:image\/jpeg;base64,/.test(url || '') && isJpeg(url.slice(23));
class Bad extends Error { constructor(status, message) { super(message); this.status = status; } }
let count = 0;

// Each protocol: how it asks for the key, reads the conversation, and tells a reply as events.
const PROTOCOLS = {
  anthropic: {
    path: '/messages',
    key: (h) => h['x-api-key'],
    models: { data: [{ type: 'model', id: 'stand-in-1', display_name: 'Stand-in 1', max_input_tokens: 200000, max_tokens: 64000 }], has_more: false },
    check(b, h) {
      if (h['anthropic-version'] !== '2026-10-21') throw new Bad(400, 'anthropic-version: unknown');
      if (!b.max_tokens) throw new Bad(400, 'max_tokens: Field required');
      for (const k of ['temperature', 'top_p', 'top_k']) if (k in b) throw new Bad(400, `${k}: not supported`);
      b.messages.forEach((m, i) => {
        const calls = m.role === 'assistant' ? m.content.filter((c) => c.type === 'tool_use') : [];
        const results = (Array.isArray(b.messages[i + 1]?.content) ? b.messages[i + 1].content : []).filter((c) => c.type === 'tool_result');
        if (calls.length !== results.length || calls.some((c, j) => results[j].tool_use_id !== c.id)) throw new Bad(400, `messages.${i}: \`tool_use\` ids were found without \`tool_result\` blocks immediately after`);
        for (const c of m.role === 'assistant' ? m.content : []) if (c.type === 'thinking' && c.signature !== `sig-${c.thinking.length}`) throw new Bad(400, `messages.${i}: thinking blocks cannot be modified`);
      });
    },
    talk: (b) => b.messages.map((m) => {
      if (m.role === 'assistant') return { role: 'assistant' };
      if (Array.isArray(m.content) && m.content.some((c) => c.type === 'text')) {
        for (const c of m.content) if (c.type === 'image' && !(c.source?.type === 'base64' && c.source.media_type === 'image/jpeg' && isJpeg(c.source.data))) throw new Bad(400, 'image: could not process');
        return { role: 'user', text: m.content.filter((c) => c.type === 'text').map((c) => c.text).join('\n\n'), pictures: m.content.filter((c) => c.type === 'image').length };
      }
      if (Array.isArray(m.content)) return { role: 'tools', results: m.content.map((c) => ({ text: c.content, error: !!c.is_error })) };
      return { role: 'user', text: m.content };
    }),
    * events(r) {
      yield { type: 'message_start', message: { id: 'msg_1', type: 'message', role: 'assistant', content: [], model: 'stand-in-1', stop_reason: null, usage: { input_tokens: 40, cache_read_input_tokens: 1200, output_tokens: 1 } } };
      yield { type: 'ping' };
      let index = -1;
      if (r.think) {
        yield { type: 'content_block_start', index: ++index, content_block: { type: 'thinking', thinking: '', signature: '' } };
        for (const p of pieces(r.think)) yield { type: 'content_block_delta', index, delta: { type: 'thinking_delta', thinking: p } };
        yield { type: 'content_block_delta', index, delta: { type: 'signature_delta', signature: `sig-${r.think.length}` } };
        yield { type: 'content_block_stop', index };
      }
      if (r.text) {
        yield { type: 'content_block_start', index: ++index, content_block: { type: 'text', text: '' } };
        for (const p of pieces(r.text)) yield { type: 'content_block_delta', index, delta: { type: 'text_delta', text: p } };
        if (r.broken) return;
        yield { type: 'content_block_stop', index };
      }
      yield { type: 'an_event_from_the_future', index };
      for (const c of r.calls || []) {
        yield { type: 'content_block_start', index: ++index, content_block: { type: 'tool_use', id: `toolu_${++count}`, name: c.name, input: {} } };
        yield { type: 'content_block_delta', index, delta: { type: 'input_json_delta', partial_json: '' } };
        if (Object.keys(c.args).length) for (const p of pieces(JSON.stringify(c.args), 11)) yield { type: 'content_block_delta', index, delta: { type: 'input_json_delta', partial_json: p } };
        yield { type: 'content_block_stop', index };
      }
      const stop = { refused: 'refusal', length: 'max_tokens' }[r.stop] || (r.calls ? 'tool_use' : 'end_turn');
      yield { type: 'message_delta', delta: { stop_reason: stop, stop_sequence: null, ...(r.stop === 'refused' ? { stop_details: { type: 'refusal', category: 'other', explanation: 'I do not do that.' } } : {}) }, usage: { output_tokens: 50 } };
      yield { type: 'message_stop' };
    },
    frame: (e) => `event: ${e.type}\ndata: ${JSON.stringify(e)}\n\n`,
    error: (status, message) => ({ type: 'error', error: { type: status === 401 ? 'authentication_error' : 'invalid_request_error', message }, request_id: 'req_1' }),
  },

  openai: {
    path: '/responses',
    key: (h) => /^Bearer (.+)$/.exec(h.authorization || '')?.[1],
    models: { object: 'list', data: [{ id: 'stand-in-reasoning', object: 'model' }, { id: 'stand-in-small', object: 'model' }] },
    check(b) {
      if (b.store !== false) throw new Bad(400, 'The stand-in keeps nothing.');
      if (b.model === 'stand-in-small' && b.include?.includes('reasoning.encrypted_content')) throw new Bad(400, 'Encrypted content is not supported with this model.');
      const open = new Set();
      for (const i of b.input) {
        if (i.type === 'reasoning' && !i.encrypted_content) throw new Bad(400, 'Reasoning without its encrypted content.');
        if (i.type === 'function_call') open.add(i.call_id);
        if (i.type === 'function_call_output' && !open.delete(i.call_id)) throw new Bad(400, `No tool call found for function call output with call_id ${i.call_id}.`);
      }
      if (open.size) throw new Bad(400, `No tool output found for function call ${[...open][0]}.`);
    },
    talk(b) {
      const out = [];
      for (const i of b.input) {
        if (i.role === 'user' && Array.isArray(i.content)) {
          for (const c of i.content) if (c.type === 'input_image' ? !isPicture(c.image_url) : c.type !== 'input_text') throw new Bad(400, `Invalid content: ${c.type}`);
          out.push({ role: 'user', text: i.content.filter((c) => c.type === 'input_text').map((c) => c.text).join('\n\n'), pictures: i.content.filter((c) => c.type === 'input_image').length });
        } else if (i.role === 'user') out.push({ role: 'user', text: i.content });
        else if (i.type === 'function_call_output') {
          if (out.at(-1)?.role !== 'tools') out.push({ role: 'tools', results: [] });
          out.at(-1).results.push({ text: i.output });
        } else if (out.at(-1)?.role !== 'assistant') out.push({ role: 'assistant' });
      }
      return out;
    },
    * events(r) {
      let n = 0;
      const ev = (type, more) => ({ type, sequence_number: n++, ...more });
      const output = [];
      yield ev('response.created', { response: { id: 'resp_1', status: 'in_progress', output: [] } });
      yield ev('response.in_progress', { response: { id: 'resp_1', status: 'in_progress', output: [] } });
      const done = (item) => { output.push(item); return ev('response.output_item.done', { output_index: output.length - 1, item }); };
      if (r.think) yield done({ type: 'reasoning', id: `rs_${++count}`, summary: [], encrypted_content: `enc-${r.think.length}` });
      if (r.stop === 'refused') {
        yield ev('response.refusal.delta', { output_index: 0, delta: 'I do not do that.' });
        yield done({ type: 'message', id: `msg_${++count}`, role: 'assistant', status: 'completed', content: [{ type: 'refusal', refusal: 'I do not do that.' }] });
      } else if (r.text) {
        yield ev('response.output_item.added', { output_index: output.length, item: { type: 'message', role: 'assistant', content: [] } });
        for (const p of pieces(r.text)) yield ev('response.output_text.delta', { output_index: output.length, content_index: 0, delta: p });
        if (r.broken) return;
        yield done({ type: 'message', id: `msg_${++count}`, role: 'assistant', status: 'completed', content: [{ type: 'output_text', text: r.text, annotations: [] }] });
      }
      for (const c of r.calls || []) {
        const item = { type: 'function_call', id: `fc_${++count}`, call_id: `call_${count}`, name: c.name, arguments: '', status: 'in_progress' };
        yield ev('response.output_item.added', { output_index: output.length, item });
        for (const p of pieces(JSON.stringify(c.args), 11)) yield ev('response.function_call_arguments.delta', { output_index: output.length, delta: p });
        yield done({ ...item, arguments: JSON.stringify(c.args), status: 'completed' });
      }
      const usage = { input_tokens: 1240, output_tokens: 50, total_tokens: 1290 };
      if (r.stop === 'length') yield ev('response.incomplete', { response: { status: 'incomplete', incomplete_details: { reason: 'max_output_tokens' }, output, usage } });
      else yield ev('response.completed', { response: { status: 'completed', output, usage } });
    },
    frame: (e) => `event: ${e.type}\ndata: ${JSON.stringify(e)}\n\n`,
    error: (status, message) => ({ error: { message, type: 'invalid_request_error', param: null, code: null } }),
  },

  local: {
    path: '/chat/completions',
    key: () => KEY,
    models: { object: 'list', data: [{ id: 'stand-in:7b', object: 'model', owned_by: 'library' }] },
    check(b) {
      let open = [];
      for (const m of b.messages) {
        if (m.role === 'tool') {
          if (!open.includes(m.tool_call_id)) throw new Bad(400, 'A tool message without its call.');
          open = open.filter((id) => id !== m.tool_call_id);
        } else if (open.length) throw new Bad(400, 'A call without its result.');
        if (m.tool_calls) open = m.tool_calls.map((c) => c.id);
      }
    },
    talk(b) {
      const out = [];
      for (const m of b.messages) {
        if (m.role === 'user' && Array.isArray(m.content)) {
          for (const c of m.content) if (c.type === 'image_url' ? !isPicture(c.image_url?.url) : c.type !== 'text') throw new Bad(400, `invalid content part: ${c.type}`);
          out.push({ role: 'user', text: m.content.filter((c) => c.type === 'text').map((c) => c.text).join('\n\n'), pictures: m.content.filter((c) => c.type === 'image_url').length });
        } else if (m.role === 'user') out.push({ role: 'user', text: m.content });
        else if (m.role === 'assistant') out.push({ role: 'assistant' });
        else if (m.role === 'tool') {
          if (out.at(-1)?.role !== 'tools') out.push({ role: 'tools', results: [] });
          out.at(-1).results.push({ text: m.content });
        }
      }
      return out;
    },
    * events(r) {
      const chunk = (delta, finish_reason = null) => ({ id: 'chatcmpl-1', object: 'chat.completion.chunk', model: 'stand-in:7b', choices: [{ index: 0, delta, finish_reason }] });
      for (const p of pieces(r.think || '')) yield chunk({ role: 'assistant', content: '', reasoning: p });
      for (const p of pieces(r.text || '')) yield chunk({ role: 'assistant', content: p });
      if (r.broken) return;
      if (r.stop === 'refused') yield chunk({ refusal: 'I do not do that.' });
      // Whole calls in one piece, as local programs send them.
      for (const [index, c] of (r.calls || []).entries()) yield chunk({ role: 'assistant', content: '', tool_calls: [{ id: `call_${++count}`, index, type: 'function', function: { name: c.name, arguments: JSON.stringify(c.args) } }] });
      yield chunk({ role: 'assistant', content: '' }, r.stop === 'length' ? 'length' : r.calls ? 'tool_calls' : 'stop');
      yield { id: 'chatcmpl-1', object: 'chat.completion.chunk', choices: [], usage: { prompt_tokens: 1240, completion_tokens: 50, total_tokens: 1290 } };
      yield '[DONE]';
    },
    frame: (e) => `data: ${typeof e === 'string' ? e : JSON.stringify(e)}\n\n`,
    error: (status, message) => ({ error: { message, type: 'api_error' } }),
  },
};

/** Start it. Resolves to { url, requests: [{ protocol, headers, body }], close() }. */
export function startStandIn(port = 0) {
  const requests = [];
  const server = createServer(async (req, res) => {
    const cors = { 'access-control-allow-origin': '*', 'access-control-allow-headers': 'content-type, authorization, x-api-key, anthropic-version, anthropic-dangerous-direct-browser-access' };
    if (req.method === 'OPTIONS') return res.writeHead(204, cors).end();
    const [, name, path] = /^\/(\w+)\/v1(\/[^?]*)/.exec(req.url) || [];
    const p = PROTOCOLS[name];
    const json = (status, body) => res.writeHead(status, { ...cors, 'content-type': 'application/json' }).end(JSON.stringify(body));
    if (!p) return json(404, { error: { message: 'Not found' } });
    try {
      if (p.key(req.headers) !== KEY) throw new Bad(401, `invalid key: ${p.key(req.headers) || 'none'}`);
      if (path === '/models') return json(200, p.models);
      if (path !== p.path) throw new Bad(404, 'Not found');
      let text = '';
      for await (const c of req) text += c;
      const body = JSON.parse(text);
      requests.push({ protocol: name, headers: req.headers, body });
      if (!body.stream || !body.tools?.length) throw new Bad(400, 'The stand-in wants a stream and tools.');
      p.check(body, req.headers);
      const reply = next(p.talk(body));
      res.writeHead(200, { ...cors, 'content-type': 'text/event-stream', 'cache-control': 'no-store' });
      for (const e of p.events(reply)) {
        if (res.destroyed) return;
        const frame = Buffer.from(p.frame(e));
        // In two pieces, to have lines and characters broken in the middle.
        res.write(frame.subarray(0, frame.length >> 1));
        await new Promise((r) => setTimeout(r, reply.slow ? 60 : STEP));
        res.write(frame.subarray(frame.length >> 1));
      }
      if (reply.broken) res.destroy(); else res.end();
    } catch (err) {
      if (res.headersSent) return void res.destroy();
      json(err.status || 500, p.error(err.status || 500, err.message));
    }
  });
  return new Promise((resolve) => server.listen(port, '127.0.0.1', () => {
    resolve({ url: `http://127.0.0.1:${server.address().port}`, requests, close: () => { server.closeAllConnections(); server.close(); } });
  }));
}

/** Milliseconds between two events: none in tests, some when a person is looking. */
let STEP = 0;
if (process.argv[1] && import.meta.url.endsWith(process.argv[1].split('/').at(-1))) {
  STEP = 12;
  const { url } = await startStandIn(Number(process.argv[2]) || 5195);
  console.log(`${url}/anthropic/v1, ${url}/openai/v1 (key "${KEY}") and ${url}/local/v1`);
}
