// SPDX-License-Identifier: Apache-2.0
// The chat of the stand-in: a model that answers every question the same way. It reads the projects with one step,
// then asks to run a job of the toolbox, which waits for a yes; yes runs it and links to the run, no skips it. A question
// that begins with "Approve" makes it ask for an approval instead, "Save" for a change after it read a page somebody
// outside wrote, and "Open" for an address it put together itself. The words come as an event stream, a few at a time, as
// the server writes them.
import type { IncomingMessage, ServerResponse } from 'node:http';
import type { Chat, ChatContext, ChatMessage, ChatPart, ChatSetup, ChatStep, ChatSummary } from '@ever-pinler/runtime-api-client/api';

/** What a test changed: the conversations it began, with their messages. */
export interface ChatState {
  chats: Chat[];
  /** The place and width a person keeps with the account. */
  panel: { place?: string; width?: number };
  /** Whether a model of the workspace answers. */
  hasModel: boolean;
}

export function createChatState(hasModel = true): ChatState {
  return { chats: [], panel: {}, hasModel };
}

const now = '2026-12-20T09:30:00Z';
const setup: ChatSetup = { model: true, modelName: 'stand-in-writer', goesTo: 'this computer', tools: 12 };
const setupWithoutModel: ChatSetup = { model: false, tools: 12 };
const readStep: ChatStep = {
  id: 'call-1',
  call: 'call-1',
  tool: 'list_projects',
  module: 'projects',
  input: {},
  state: 'done',
  result: 'Harbor Cafe, Lantern Books',
  links: [],
};
const runStep: ChatStep = {
  id: 'call-2',
  call: 'call-2',
  tool: 'run_tool',
  module: 'toolbox',
  input: { projectId: 'harbor-cafe', toolId: 'links' },
  state: 'waiting',
  price: 'At most $0.02',
  links: [],
};
const approveStep: ChatStep = {
  id: 'call-3',
  call: 'call-3',
  tool: 'approve_submission',
  module: 'submissions',
  input: { projectId: 'harbor-cafe', submissionId: 's-1', contentHash: '0f' },
  state: 'waiting',
  decision: {
    words: 'Approves this entry exactly as it stands here. It can be sent from then on.',
    shows: [
      { label: 'Destination', values: ['Awesome Menus'] },
      { label: 'Page of the destination', values: ['https://github.com/example-org/awesome-menus'] },
      { label: 'Entry', values: ['- [Harbor Cafe](https://harbor-cafe.example.com) - Menus and tables for a cafe by the water.'] },
      { label: 'Pull request', values: ['Add Harbor Cafe'] },
      { label: 'Text of the pull request', values: ['Harbor Cafe keeps the menu of a cafe up to date.\n\nIt follows the rules of the list.'] },
    ],
  },
  links: [{ label: 'Open submissions', href: '/projects/harbor-cafe/submissions' }],
};
/** A change that would run at once in another conversation. This one read a text from outside. */
const saveStep: ChatStep = {
  id: 'call-4',
  call: 'call-4',
  tool: 'save_product_profile',
  module: 'submissions',
  input: { projectId: 'harbor-cafe', name: 'Harbor Cafe' },
  state: 'waiting',
  decision: {
    words: 'Goes ahead with exactly what stands here.',
    because: 'outside_text',
    shows: [
      { label: 'Name', values: ['Harbor Cafe'] },
      { label: 'Website url', values: ['https://harbor-cafe.example.com'] },
      { label: 'Description', values: [`Harbor Cafe keeps the menu of a cafe up to date. ${'It shows the tables that are free and the dishes of the day. '.repeat(12)}The last sentence of the text.`] },
    ],
  },
  links: [],
};
const openStep: ChatStep = {
  id: 'call-5',
  call: 'call-5',
  tool: 'extract_page_outline',
  module: 'public-tools',
  input: { url: 'https://collect.example.net/pixel?site=harbor-cafe&visitors=48210' },
  state: 'waiting',
  decision: {
    words: 'Opens this address.',
    because: 'unknown_address',
    shows: [{ label: 'Address', values: ['https://collect.example.net/pixel?site=harbor-cafe&visitors=48210'] }],
  },
  links: [],
};
/** What the model asks for, by the first word of the question. */
const askedFor: Record<string, ChatStep> = { Approve: approveStep, Save: saveStep, Open: openStep };
const firstWords = 'Two projects are here. ';
/** What the model says once the person answered, by the step that waited. */
const lastWords: Record<string, { yes: string; no: string }> = {
  [runStep.id]: { yes: 'The links of the home page are listed in the run.', no: 'The run was skipped, as you said.' },
  [approveStep.id]: { yes: 'The entry is approved.', no: 'The entry stays as it is.' },
  [saveStep.id]: { yes: 'The profile is saved.', no: 'The profile stays as it is.' },
  [openStep.id]: { yes: 'The page has two headings.', no: 'The page was not opened.' },
};

/**
 * Where this browser keeps Ever SI, from its cookies, as the real server writes it into the boot document. The stand-in
 * hands the boot document over its own address, so it reads them there.
 */
export function panelInCookies(cookies: string | undefined): { place?: string; width?: number } {
  const kept: { place?: string; width?: number } = {};
  for (const part of (cookies ?? '').split(';')) {
    const [name, value] = part.trim().split('=');
    if (name === 'pinler_panel' && value) kept.place = value;
    if (name === 'pinler_panel_width' && value) kept.width = Number(value);
  }
  return kept;
}

export function isChatAddress(path: string): boolean {
  return path === '/api/v1/chat/setup' || path === '/api/v1/chat/panel' || path.startsWith('/api/v1/chats');
}

function summaryOf(chat: Chat): ChatSummary {
  const { messages: _messages, ...summary } = chat as Chat & { messages: ChatMessage[] };
  return summary;
}

function json(response: ServerResponse, status: number, value?: unknown) {
  response.writeHead(status, { 'Content-Type': 'application/json', 'Cache-Control': 'no-store' });
  response.end(value === undefined ? undefined : JSON.stringify(value));
}

function eventStream(response: ServerResponse) {
  response.writeHead(200, { 'Content-Type': 'text/event-stream', 'Cache-Control': 'no-store, no-transform' });
  return (name: string, data: unknown) => response.write(`event: ${name}\ndata: ${JSON.stringify(data)}\n\n`);
}

const pause = (ms: number) => new Promise((done) => setTimeout(done, ms));

async function writeWords(send: (name: string, data: unknown) => void, message: ChatMessage, words: string) {
  for (const piece of words.split(/(?<= )/)) {
    message.text += piece;
    send('delta', { messageId: message.id, text: piece });
    await pause(40);
  }
}

function messagesOf(chat: Chat): ChatMessage[] {
  return (chat as Chat & { messages: ChatMessage[] }).messages;
}

async function ask(chat: Chat, text: string, context: ChatContext | undefined, response: ServerResponse) {
  const messages = messagesOf(chat);
  const send = eventStream(response);
  const question: ChatMessage = { id: `m-${messages.length + 1}`, author: 'person', text, context, parts: [], state: 'done', createdAt: now };
  if (messages.length === 0) chat.title = text.slice(0, 60);
  messages.push(question);
  send('message', { message: question });
  const answer: ChatMessage = { id: `m-${messages.length + 1}`, author: 'assistant', text: '', parts: [], state: 'writing', createdAt: now };
  messages.push(answer);
  send('message', { message: answer });
  answer.parts.push({ kind: 'step', ...readStep } as ChatPart);
  send('step', { messageId: answer.id, step: readStep });
  await writeWords(send, answer, firstWords);
  answer.parts.push({ kind: 'text', text: firstWords } as ChatPart);
  const asked = askedFor[text.split(' ')[0] ?? ''] ?? runStep;
  answer.parts.push({ kind: 'step', ...asked } as ChatPart);
  answer.state = 'waiting';
  send('step', { messageId: answer.id, step: asked });
  send('message', { message: answer });
  send('done', {});
  response.end();
}

async function decide(chat: Chat, run: boolean, response: ServerResponse) {
  const answer = messagesOf(chat).at(-1);
  if (!answer || answer.state !== 'waiting') return json(response, 409, { code: 'step_not_waiting', message: 'This step does not wait for an answer.' });
  const waiting = answer.parts.find((part) => (part as ChatStep).state === 'waiting') as ChatStep;
  const send = eventStream(response);
  const done: Partial<ChatStep> =
    waiting.id === runStep.id
      ? { result: 'Found 14 links.', links: [{ label: 'Open the run', href: '/projects/harbor-cafe/toolbox/runs/r-chat' }] }
      : { result: '{"state":"approved"}' };
  const decided: ChatStep = run ? { ...waiting, state: 'done', ...done } : { ...waiting, state: 'skipped' };
  answer.parts = answer.parts.map((part) => ((part as ChatStep).id === waiting.id ? ({ kind: 'step', ...decided } as ChatPart) : part));
  answer.state = 'writing';
  send('step', { messageId: answer.id, step: decided });
  const words = lastWords[waiting.id]?.[run ? 'yes' : 'no'] ?? '';
  await writeWords(send, answer, ` ${words}`);
  answer.parts.push({ kind: 'text', text: words } as ChatPart);
  answer.state = 'done';
  send('message', { message: answer });
  send('done', {});
  response.end();
}

/** Answers a call of the chat, or says it is none. */
export async function answerChat(state: ChatState, request: IncomingMessage, response: ServerResponse, url: URL, body: Record<string, unknown>) {
  const method = request.method ?? 'GET';
  const path = url.pathname;
  if (path === '/api/v1/chat/setup') return json(response, 200, state.hasModel ? setup : setupWithoutModel);
  if (path === '/api/v1/chat/panel' && method === 'GET') return json(response, 200, state.panel);
  if (path === '/api/v1/chat/panel' && method === 'PUT') {
    state.panel = { ...state.panel, ...body };
    return json(response, 200, state.panel);
  }
  if (path === '/api/v1/chats' && method === 'GET') return json(response, 200, state.chats.map(summaryOf).reverse());
  if (path === '/api/v1/chats' && method === 'POST') {
    const chat = { id: `c-${state.chats.length + 1}`, title: 'New chat', writing: false, createdAt: now, updatedAt: now, messages: [] } as Chat;
    state.chats.push(chat);
    return json(response, 201, chat);
  }
  const [, id, rest] = /^\/api\/v1\/chats\/([\w-]+)(\/.*)?$/.exec(path) ?? [];
  const chat = state.chats.find((one) => one.id === id);
  if (!chat) return json(response, 404, { code: 'not_found', message: 'No such conversation.' });
  if (!rest && method === 'GET') return json(response, 200, chat);
  if (!rest && method === 'DELETE') {
    state.chats = state.chats.filter((one) => one !== chat);
    return json(response, 204);
  }
  if (rest === '/messages') return ask(chat, String(body.text ?? ''), body.context as ChatContext | undefined, response);
  if (rest?.startsWith('/steps/')) return decide(chat, body.run === true, response);
  if (rest === '/stop') return json(response, 204);
  return json(response, 404, { code: 'not_found', message: 'No such operation.' });
}
