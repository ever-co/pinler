// SPDX-License-Identifier: Apache-2.0
import type { ChatMessage } from '@ever-pinler/runtime-api-client/api';
import { expect, test } from 'vitest';
import { type OwnTurn, threadOf, withTurn } from './own.ts';

const question = {
  feature: { id: 'words', labels: { en: { count: 'Count the words' } } },
  entry: { id: 'count', label: 'count', position: 1, view: async () => ({ default: () => null }) },
};
const turn = (id: string, after?: string): OwnTurn => ({ id, question, words: 'Count the words', after });
const message = (id: string) => ({ id, author: 'assistant', parts: [], state: 'done', text: '' }) as unknown as ChatMessage;
const ids = (items: readonly { id: string }[]) => items.map(({ id }) => id);

test('a question Pinler answers itself stands where it was asked', () => {
  const messages = [message('m1'), message('m2')];
  const turns = [turn('first'), turn('between', 'm1'), turn('also between', 'm1'), turn('last', 'm2')];
  expect(ids(threadOf(messages, turns))).toEqual(['first', 'm1', 'between', 'also between', 'm2', 'last']);
});

test('what was asked after an answer that is written again moves to the end and stays the same object', () => {
  const asked = turn('own', 'm2');
  expect(ids(threadOf([message('m1')], [asked]))).toEqual(['m1', 'own']);
  const again = threadOf([message('m1'), message('m3')], [asked]);
  expect(ids(again)).toEqual(['m1', 'm3', 'own']);
  expect(again.at(-1)).toBe(asked);
});

test('a conversation keeps its last 30 of them', () => {
  let turns: readonly OwnTurn[] = [];
  for (let count = 1; count <= 32; count += 1) turns = withTurn(turns, turn(String(count)));
  expect(turns).toHaveLength(30);
  expect([turns[0]?.id, turns.at(-1)?.id]).toEqual(['3', '32']);
});
