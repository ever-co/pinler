// SPDX-License-Identifier: Apache-2.0
/**
 * The answers of the chat as they are written. The server sends them as an event stream to a POST, which
 * `EventSource` cannot send, so the body is read here; the other operations of the chat are in the generated client.
 */
import { type Call, streamApi } from '../call.ts';
import type { ChatContext, ChatMessage, ChatStep } from '../generated/types.ts';

/** One frame of the stream, as `crates/modules/chat/src/turn/frames.rs` writes it. */
export type ChatFrame =
  | { kind: 'message'; message: ChatMessage }
  | { kind: 'delta'; messageId: string; text: string }
  | { kind: 'step'; messageId: string; step: ChatStep }
  | { kind: 'error'; code: string; message: string }
  | { kind: 'done' };

interface StreamEvent {
  name: string;
  data: string;
}

/** The whole events in `buffer`, and the start of the next one, which waits for more text. */
export function splitEvents(buffer: string): { events: StreamEvent[]; rest: string } {
  const blocks = buffer.replaceAll('\r\n', '\n').split('\n\n');
  const rest = blocks.pop() ?? '';
  const events: StreamEvent[] = [];
  for (const block of blocks) {
    let name = 'message';
    const data: string[] = [];
    for (const line of block.split('\n')) {
      if (line.startsWith('event:')) name = line.slice(6).trim();
      if (line.startsWith('data:')) data.push(line.slice(5).replace(/^ /, ''));
    }
    if (data.length > 0) events.push({ name, data: data.join('\n') });
  }
  return { events, rest };
}

/** The frame of an event, none for an event this app does not know. */
export function frameOf(event: StreamEvent): ChatFrame | undefined {
  let data: Record<string, unknown>;
  try {
    data = JSON.parse(event.data) as Record<string, unknown>;
  } catch {
    return undefined;
  }
  switch (event.name) {
    case 'message':
      return { kind: 'message', message: data.message as ChatMessage };
    case 'delta':
      return { kind: 'delta', messageId: String(data.messageId), text: String(data.text) };
    case 'step':
      return { kind: 'step', messageId: String(data.messageId), step: data.step as ChatStep };
    case 'error':
      return { kind: 'error', code: String(data.code), message: String(data.message) };
    case 'done':
      return { kind: 'done' };
    default:
      return undefined;
  }
}

async function streamed(path: string, body: unknown, onFrame: (frame: ChatFrame) => void, signal?: AbortSignal) {
  let buffer = '';
  const settings: Call = { method: 'POST', body };
  if (signal) settings.signal = signal;
  await streamApi(path, settings, (text) => {
    const { events, rest } = splitEvents(buffer + text);
    buffer = rest;
    for (const event of events) {
      const frame = frameOf(event);
      if (frame) onFrame(frame);
    }
  });
}

const chats = 'chats';

/** A question, or `retry` for the last answer again, with the answer as it is written. */
export function askChat(
  chat: string,
  asked: { text?: string; context?: ChatContext; retry?: boolean },
  onFrame: (frame: ChatFrame) => void,
  signal?: AbortSignal,
) {
  return streamed(`${chats}/${encodeURIComponent(chat)}/messages`, asked, onFrame, signal);
}

/** Yes or no to a step that waits, with the rest of the answer as it is written. */
export function answerChatStep(
  chat: string,
  step: string,
  run: boolean,
  onFrame: (frame: ChatFrame) => void,
  signal?: AbortSignal,
) {
  return streamed(`${chats}/${encodeURIComponent(chat)}/steps/${encodeURIComponent(step)}`, { run }, onFrame, signal);
}
