// The assistant: a conversation about the open project, with a model of the user's choice. What it
// changes comes as a proposal. See ARCHITECTURE.md, section 7.
//
//   services.js      the services on offer, what was chosen, what the user is told
//   transport.js     requests and keys
//   adapters/        the languages the services speak
//   tools.json       what the assistant can do; tools.js does it
//   conversation.js  the loop of asking and doing
//   setup.js         the dialog for service, key and model

import { register, style, showPanel, openDialog, helpButton } from '../../shell.js';
import { state, on, goTo, currentSheet, currentTab } from '../../store.js';
import { seenAs, layoutSeen } from '../../view.js';
import { h, icon, toast } from '../../ui.js';
import { call } from '../../core.js';
import { centerOn, toScreen } from '../../editor.js';
import { showProposal } from '../../proposal/index.js';
import { itemAt } from '../../proposal/preview.js';
import { currentService, isLocal } from './services.js';
import { loadTools, Workbench } from './tools.js';
import { Conversation } from './conversation.js';
import { mountSetup } from './setup.js';

style(new URL('./assistant.css', import.meta.url));

const ICON_SEND = 'M12 19V5 M6 11l6-6 6 6';
const ICON_STOP = 'M7 7h10v10H7z';

let workbench, talk;
/** While the model works: { abort }. */
let busy = null;
/** What went wrong last, or a word about how the last reply ended. */
let problem = '';
/** The proposal the user is looking at, and how many steps of the draft are in it. */
let offered = null;
let offeredSteps = 0;
/** Lines between the turns: { at: number of turns before it, text }. */
let notes = [];
let ui = null;

function restart() {
  busy?.abort.abort(new DOMException('Stopped.', 'AbortError'));
  busy = null;
  offered = null;
  offeredSteps = 0;
  problem = '';
  notes = [];
  workbench = new Workbench(() => state.project, () => state.config);
  talk = new Conversation(workbench);
  draw();
}

const note = (text) => { notes.push({ at: talk.turns.length, text }); };

// ---- asking ------------------------------------------------------------------------------------------

async function send(text) {
  if (busy || !text.trim()) return;
  if (!currentService()) return openDialog('assistant-setup');
  rebase();
  talk.say(text.trim());
  ui.input.value = '';
  grow();
  await go();
}

/** Let the model answer what is waiting for an answer. */
async function go() {
  const service = currentService();
  if (busy || !service) return;
  const mine = { abort: new AbortController() };
  const conversation = talk;
  busy = mine;
  problem = '';
  draw();
  const here = () => busy === mine;
  try {
    const { stop, note: said } = await conversation.answer(service, {
      signal: mine.abort.signal,
      on: { text: (t) => here() && stream(t), step: () => here() && draw(), tool: () => here() && draw() },
    });
    if (!here()) return;
    problem = {
      length: 'The answer was cut off: it became too long for the model.',
      refused: `The model declined to answer.${said ? ` It says: ${said}` : ''}`,
      rounds: 'The assistant stopped after many steps without finishing. Tell it to go on, or ask for less at a time.',
    }[stop] || '';
  } catch (err) {
    if (!here()) return;
    problem = mine.abort.signal.aborted ? 'Stopped.' : String(err?.message || err);
  }
  busy = null;
  draw();
  if (!problem && workbench.draft?.steps.length > offeredSteps) void propose();
}

// ---- proposals ---------------------------------------------------------------------------------------

/** What the user did meanwhile comes first. */
function rebase() {
  const lost = workbench.rebase();
  if (lost.length) talk.news.push(`The user changed the same things as your draft meanwhile. Not in the draft any more: ${lost.join('; ')}.`);
}

async function propose() {
  rebase();
  const draft = workbench.draft;
  const mine = {};
  offered = mine;
  offeredSteps = draft.steps.length;
  const proposal = draft.proposal(`Made by ${currentService()?.model || 'the assistant'}. Look it over before you accept.`);
  if (!proposal.changes.length) return settle('The changes cancel each other out; there is nothing to propose.', 'The draft changes nothing, so no proposal was shown.');
  draw();
  const decided = showProposal(proposal, { base: draft.base });
  reveal(proposal, draft.base);
  const decision = await decided;
  // Another proposal, conversation or project took its place.
  if (offered !== mine) return;
  if (decision === 'rejected') return settle('You rejected the proposal.', 'The user rejected the proposal. The project is as it was before; your draft is gone.');
  const open = new Set(call('proposal.between', { title: '', summary: '', before: seenAs(structuredClone(state.project), layoutSeen(draft.base)), after: draft.project }).changes.flatMap((c) => c.items));
  const left = proposal.changes.filter((c) => c.items.some((k) => open.has(k))).map((c) => c.text);
  if (left.length) settle('You accepted part of the proposal.', `The user accepted part of the proposal. Left out: ${left.join('; ')}.`);
  else settle('You accepted the proposal. Undo takes it back.', 'The user accepted the proposal; the changes are in the project.');
}

/** Bring what is proposed on a sheet into view, when it is not. */
function reveal(proposal, base) {
  if (state.mode !== 'schematic') return;
  const places = proposal.changes.flatMap((c) => c.items).map((k) => itemAt(proposal.project, k) || itemAt(base, k)).filter((p) => p?.sheet);
  if (!places.length) return;
  const here = places.some((p) => p.sheet === currentSheet().id);
  const sheet = here ? currentSheet().id : places[0].sheet;
  if (!here) {
    const use = state.analysis?.netlist?.instances.find((i) => i.sheet === sheet);
    if (!use) return;
    goTo(use.key.split('/').filter(Boolean));
  }
  const on = places.filter((p) => p.sheet === sheet);
  const { clientWidth: w, clientHeight: ht } = document.getElementById('canvas');
  if (here && on.every((p) => { const [x, y] = toScreen(p.x, p.y); return x > 70 && y > 30 && x < w - 30 && y < ht - 60; })) return;
  const middle = (k) => (Math.min(...on.map((p) => p[k])) + Math.max(...on.map((p) => p[k]))) / 2;
  centerOn(middle('x'), middle('y'), 0);
}

/** The user has decided: tell the model with the next message, and start the next draft afresh. */
function settle(forUser, forModel) {
  offered = null;
  note(forUser);
  talk.news.push(forModel);
  // A draft the model is still working on goes on, and is proposed again when it is done.
  if (!busy) { workbench.draft = null; offeredSteps = 0; }
  draw();
  showPanel('assistant');
}

// ---- the panel ---------------------------------------------------------------------------------------

/** Text with `code` and **bold**, as elements. Everything else a model writes stays plain text. */
function words(text) {
  return text.split(/(`[^`\n]+`|\*\*[^*\n]+\*\*)/).map((t) => (/^`.+`$/.test(t) ? h('code', {}, t.slice(1, -1)) : /^\*\*.+\*\*$/.test(t) ? h('strong', {}, t.slice(2, -2)) : t)).filter(Boolean);
}

const said = (who, text) => h('div', { class: `turn ${who}` }, words(text));

function steps(turn) {
  return turn.results.filter((r) => r.about).map((r) => h('div', { class: 'step' + (r.error ? ' failed' : ''), title: r.error ? r.text : '' }, icon(r.error ? 'flag' : 'M5 12l5 5 9-10'), h('span', {}, r.about, r.error ? h('span', { class: 'why' }, r.text.slice(0, 200)) : null)));
}

const EXAMPLES = ['What does this circuit do?', 'Check the schematic and explain the findings.', 'Add a power LED to the 5 V net.'];

function welcome(service) {
  if (!service) {
    return h('div', { class: 'welcome' },
      h('p', {}, 'Ask about your design, or have it changed. Changes come as a proposal that you accept or reject.'),
      h('p', { class: 'muted' }, 'You choose the model: from a service where you have an account, or one that runs on this computer. Nothing is sent before that.'),
      h('button', { class: 'primary', onclick: () => openDialog('assistant-setup') }, 'Choose a service'));
  }
  return h('div', { class: 'welcome' }, h('p', { class: 'muted' }, 'For example:'), EXAMPLES.map((t) => h('button', { class: 'outline', onclick: () => { ui.input.value = t; grow(); ui.input.focus(); } }, t)));
}

function stream(text) {
  ui.live.hidden = !text;
  ui.live.replaceChildren(...words(text));
  ui.wait.hidden = !!text;
  follow();
}

/** Keep the end in view, unless the user has scrolled up to read. */
function follow(force = false) {
  const el = ui.log;
  if (force || el.scrollHeight - el.scrollTop - el.clientHeight < 80) el.scrollTop = el.scrollHeight;
}

function grow() {
  ui.input.style.height = 'auto';
  ui.input.style.height = Math.min(ui.input.scrollHeight + 2, 160) + 'px';
}

const thousands = (n) => (n < 1000 ? String(n) : `${(n / 1000).toFixed(n < 10000 ? 1 : 0)}k`);

function draw() {
  if (!ui) return;
  const service = currentService();
  const host = service && new URL(service.url).host;
  ui.service.replaceChildren(...(service ? [h('strong', {}, service.model), h('span', { class: 'muted' }, isLocal(service.url) ? `on this computer (${host})` : `sends to ${host}`)] : [h('strong', {}, 'No service chosen')]));
  ui.fresh.disabled = talk.empty;

  const log = [];
  const noteAt = (i) => notes.filter((n) => n.at === i).forEach((n) => log.push(h('div', { class: 'between' }, n.text)));
  talk.turns.forEach((t, i) => {
    noteAt(i);
    if (t.role === 'user') log.push(said('user', t.shown));
    else if (t.role === 'tools') log.push(...steps(t));
    else if (t.text) log.push(said('assistant', t.text));
  });
  noteAt(talk.turns.length);
  if (talk.empty) log.push(welcome(service));
  if (problem) log.push(h('div', { class: problem === 'Stopped.' ? 'between' : 'problem', role: 'alert' }, problem));
  if (!busy) {
    const draft = workbench.draft && workbench.draft.steps.length > offeredSteps;
    const buttons = [
      talk.waiting && service ? h('button', { class: 'outline', onclick: () => void go() }, problem === 'Stopped.' ? 'Go on' : 'Try again') : null,
      problem && draft ? h('button', { class: 'outline', onclick: () => void propose() }, 'Show the changes so far') : null,
      offered ? h('button', { class: 'outline', onclick: () => showPanel('proposal') }, 'Show the proposal') : null,
    ].filter(Boolean);
    if (buttons.length) log.push(h('div', { class: 'actions' }, buttons));
  }
  ui.live.hidden = true;
  ui.wait.hidden = !busy;
  ui.log.replaceChildren(...log, ui.live, ui.wait);
  ui.send.replaceChildren(icon(busy ? ICON_STOP : ICON_SEND));
  ui.send.title = busy ? 'Stop' : 'Send (Enter)';
  ui.send.setAttribute('aria-label', busy ? 'Stop' : 'Send');
  const { input, output } = talk.tokens;
  ui.tokens.textContent = input + output ? `${thousands(input)} tokens sent, ${thousands(output)} received` : '';
  follow(!!busy);
}

function mount(el) {
  ui = {
    service: h('button', { class: 'plain service', title: 'Service, key and model', onclick: () => openDialog('assistant-setup') }),
    fresh: h('button', { class: 'small', title: 'Forget this conversation and start a new one', onclick: restart }, 'New'),
    log: h('div', { class: 'log', role: 'log', 'aria-label': 'Conversation' }),
    live: h('div', { class: 'turn assistant', hidden: true }),
    wait: h('div', { class: 'wait', hidden: true }, h('span', {}), h('span', {}), h('span', {})),
    input: h('textarea', { rows: 1, placeholder: 'Ask, or say what to change', 'aria-label': 'Message to the assistant', oninput: grow }),
    send: h('button', { class: 'primary send', onclick: () => (busy ? busy.abort.abort(new DOMException('Stopped.', 'AbortError')) : void send(ui.input.value)) }),
    tokens: h('span', { class: 'muted' }),
  };
  ui.input.addEventListener('keydown', (e) => {
    e.stopPropagation(); // the drawing listens to single letters
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); void send(ui.input.value); }
  });
  el.append(h('div', { class: 'head' }, ui.service, ui.fresh, helpButton('panel/assistant')), ui.log, h('div', { class: 'composer' }, ui.input, ui.send), h('div', { class: 'foot' }, ui.tokens));
  draw();
}

const open = () => { showPanel('assistant'); ui?.input.focus(); };

let openSetup;
register({
  id: 'assistant',
  menu: [
    { menu: 'tools', group: 'Assistant', label: 'Ask the assistant', key: 'Alt+A', action: open },
    { menu: 'tools', group: 'Assistant', label: 'Service and model…', action: () => openDialog('assistant-setup') },
  ],
  panels: [{ id: 'assistant', side: 'right', title: 'Assistant', order: 5, mount }],
  dialogs: [{ id: 'assistant-setup', mount: (el) => { openSetup = mountSetup(el, draw); }, open: () => openSetup() }],
});

// Every open project has a conversation of its own. Going to another one stops the model.
const talks = new WeakMap();
let ofTab = currentTab();
on('project', () => {
  const tab = currentTab();
  if (tab === ofTab) return restart();
  if (busy) { busy.abort.abort(new DOMException('Stopped.', 'AbortError')); problem = 'Stopped.'; }
  talks.set(ofTab, { workbench, talk, problem, notes, offeredSteps, typed: ui?.input.value || '', again: !!offered });
  ofTab = tab;
  const before = talks.get(tab);
  restart();
  if (ui) { ui.input.value = before?.typed || ''; grow(); }
  if (!before) return;
  ({ workbench, talk, problem, notes, offeredSteps } = before);
  draw();
  // The proposal that was open closed when the project went to the back.
  if (before.again) setTimeout(() => { if (ofTab === tab && !busy && !offered && workbench.draft) void propose(); });
});
restart();
loadTools().catch((err) => { console.error(err); toast('The list of tools of the assistant could not be loaded.', 'error'); });
