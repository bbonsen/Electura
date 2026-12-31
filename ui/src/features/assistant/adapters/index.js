// The languages model services speak. An adapter turns the conversation into a request and the reply
// into the same few facts, whoever sends it; nothing outside this folder knows one service from
// another.
//
//   auth                      how the key is sent: 'api-key' or 'bearer'
//   models                    path of the list of models; readModels(json) -> [{ id, name, context?, output?, tools? }]
//   request(q)                { path, headers, body } for { model, system, turns, tools, relax }
//   reader({ onText })        event(data) for each event of the stream; result() -> reply
//   relax(status, message)    name of something this service does not know, to ask again without it
//
// A reply is { text, calls: [{ id, name, args, error? }], stop, note, usage: { input, output }, raw }.
// `stop` is 'end', 'tools', 'length', 'refused' or 'failed'. `raw` is the reply as the service gave
// it: models that think want their own words back unchanged, so a later request to the same model
// uses it, and one to another model is made from text and calls.
//
// Turns are { role: 'user', text, pictures? } with pictures as [{ type: 'image/jpeg', data: base64 }], { role: 'assistant', text, calls, raw, from } and
// { role: 'tools', results: [{ id, name, text, error }] }. Requests are made from them the same way
// every time: a conversation is only ever added to.

import { anthropic } from './anthropic.js';
import { responses } from './openai-responses.js';
import { chat } from './openai-chat.js';

export const ADAPTERS = { anthropic, responses, chat };

/** What went wrong, from the body of an error reply. */
export function errorText(body) {
  try {
    const json = JSON.parse(body);
    const e = Array.isArray(json) ? json[0]?.error : json.error;
    return String(e?.message || (typeof e === 'string' ? e : '') || json.message || '').slice(0, 600);
  } catch {
    return body.replace(/<[^>]*>/g, ' ').replace(/\s+/g, ' ').trim().slice(0, 300);
  }
}

/** Collects the lines of a stream of server-sent events and hands on the data of each event. */
export function eventReader(onData) {
  let data = [];
  const flush = () => { if (data.length) { const text = data.join('\n'); data = []; onData(text); } };
  return {
    line(line) {
      if (line === '') flush();
      else if (line.startsWith('data:')) data.push(line.slice(line[5] === ' ' ? 6 : 5));
    },
    end: flush,
  };
}
