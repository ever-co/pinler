// SPDX-License-Identifier: Apache-2.0
/** The messages of a conversation as the frames of the stream change them. */
import type { ChatMessage, ChatPart, ChatStep } from '@ever-pinler/runtime-api-client/api';
import type { ChatFrame as Frame } from '@ever-pinler/runtime-api-client/chat';

function withWords(parts: readonly ChatPart[], words: string): ChatPart[] {
  const last = parts.at(-1);
  if (last?.kind === 'text') return [...parts.slice(0, -1), { kind: 'text', text: last.text + words }];
  return [...parts, { kind: 'text', text: words }];
}

function withStep(parts: readonly ChatPart[], step: ChatStep): ChatPart[] {
  const placed: ChatPart = { kind: 'step', ...step };
  const at = parts.findIndex((part) => part.kind === 'step' && part.id === step.id);
  if (at === -1) return [...parts, placed];
  return parts.map((part, index) => (index === at ? placed : part));
}

function changed(messages: readonly ChatMessage[], id: string, change: (message: ChatMessage) => ChatMessage) {
  return messages.map((message) => (message.id === id ? change(message) : message));
}

/** The messages after one frame. A frame of a message that is not there changes nothing, but a whole message is added. */
export function applied(messages: readonly ChatMessage[], frame: Frame): readonly ChatMessage[] {
  switch (frame.kind) {
    case 'message': {
      const known = messages.some((message) => message.id === frame.message.id);
      if (!known) return [...messages, frame.message];
      return changed(messages, frame.message.id, () => frame.message);
    }
    case 'delta':
      return changed(messages, frame.messageId, (message) => ({
        ...message,
        text: message.text + frame.text,
        parts: withWords(message.parts, frame.text),
      }));
    case 'step':
      return changed(messages, frame.messageId, (message) => ({ ...message, parts: withStep(message.parts, frame.step) }));
    default:
      return messages;
  }
}

/** Whether the last answer is being written now. */
export function isWriting(messages: readonly ChatMessage[]): boolean {
  return messages.at(-1)?.state === 'writing';
}

/** The step of the last answer that waits for the person, if one does. */
export function waitingStep(messages: readonly ChatMessage[]): ChatStep | undefined {
  const last = messages.at(-1);
  if (last?.author !== 'assistant') return undefined;
  for (const part of last.parts) {
    if (part.kind === 'step' && part.state === 'waiting') return part;
  }
  return undefined;
}

/** Whether the last answer can be written again: it ended, and not by waiting for the person. */
export function canRetry(messages: readonly ChatMessage[]): boolean {
  const last = messages.at(-1);
  if (last?.author !== 'assistant') return false;
  return last.state === 'failed' || last.state === 'stopped' || last.state === 'done';
}
