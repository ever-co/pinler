// SPDX-License-Identifier: Apache-2.0
import type { ChatMessage, ChatStep } from '@ever-pinler/runtime-api-client/api';
import { expect, test } from 'vitest';
import { applied, canRetry, isWriting, waitingStep } from './conversation.ts';

const answer: ChatMessage = {
  id: 'a',
  author: 'assistant',
  text: '',
  parts: [],
  state: 'writing',
  createdAt: '2026-03-02T09:00:00Z',
};

const step: ChatStep = {
  id: 's',
  call: 'c1',
  tool: 'run_tool',
  module: 'toolbox',
  input: {},
  state: 'running',
};

test('words join the last text, a step stands between texts and changes in place', () => {
  let messages: readonly ChatMessage[] = applied([], { kind: 'message', message: answer });
  messages = applied(messages, { kind: 'delta', messageId: 'a', text: 'Let me ' });
  messages = applied(messages, { kind: 'delta', messageId: 'a', text: 'look.' });
  messages = applied(messages, { kind: 'step', messageId: 'a', step });
  messages = applied(messages, { kind: 'step', messageId: 'a', step: { ...step, state: 'waiting', price: 'At most $0.25' } });
  messages = applied(messages, { kind: 'delta', messageId: 'a', text: 'Say yes.' });
  const [only] = messages;
  expect(only?.text).toBe('Let me look.Say yes.');
  expect(only?.parts.map((part) => part.kind)).toEqual(['text', 'step', 'text']);
  expect(isWriting(messages)).toBe(true);
  expect(waitingStep(messages)?.price).toBe('At most $0.25');
});

test('a whole message replaces the one of its id, and a frame of another message changes nothing', () => {
  const done = { ...answer, text: 'Done.', state: 'done' as const };
  const messages = applied(applied([answer], { kind: 'message', message: done }), { kind: 'delta', messageId: 'x', text: '!' });
  expect(messages).toEqual([done]);
  expect(canRetry(messages)).toBe(true);
  expect(canRetry([{ ...done, state: 'waiting' }])).toBe(false);
});
