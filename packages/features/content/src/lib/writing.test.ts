// SPDX-License-Identifier: Apache-2.0
import type { WritingJobState } from '@ever-pinler/runtime-api-client/api';
import { beforeAll, expect, test } from 'vitest';
import { contentTexts } from '../texts/texts.ts';
import { beforeStartLine, beingWritten, finishedWriting, monthIsFull, writingLine, writingUnderway } from './writing.ts';

beforeAll(() => contentTexts.load());

test('a writing job reads as what the person waits for', () => {
  const writers = [{ id: 'claude', name: 'Claude' }];
  const line = (state: WritingJobState, writerId = 'claude') => writingLine({ state, writerId }, writers);
  expect(line('queued')).toBe('Claude starts on it in a moment.');
  expect(line('running')).toBe('Claude is writing it. This takes a minute or two.');
  expect(line('done')).toBe('Claude wrote the draft. It is under Articles.');
  expect(line('failed')).toBe('The last attempt failed.');
  expect(line('running', 'gone')).toBe('The writing model is writing it. This takes a minute or two.');
  expect(writingUnderway({ state: 'running' })).toBe(true);
  expect(writingUnderway({ state: 'failed' })).toBe(false);
  expect(writingUnderway(null)).toBe(false);
});

test('the queue is read again only while a headline is being written', () => {
  const item = (id: string, state?: WritingJobState) => ({ id, writing: state ? { state } : null });
  const writing = { items: [item('a', 'running'), item('b'), item('c', 'failed')] };
  expect(beingWritten(writing)).toEqual(['a']);
  expect(beingWritten(undefined)).toEqual([]);
  expect(finishedWriting(writing, { items: [item('b')] })).toBe(true);
  expect(finishedWriting(writing, { items: [item('a', 'running')] })).toBe(false);
  expect(finishedWriting(undefined, writing)).toBe(false);
});

test('a person reads what an attempt uses, what it counts in the month and what was used before', () => {
  const most = [{ amount: 32_000, unit: 'tokens in the answer' }];
  const month = { month: '2026-12', units: 1, reservedUnits: 7, limit: 10, remaining: 3 };
  const price = { most, mostUsd: null, service: 'Anthropic', month };
  const uses = 'One attempt uses at most 32,000 tokens in the answer, on your account at Anthropic. Your account there says what that costs.';
  expect(beforeStartLine(price)).toBe(`${uses} It counts as one metered run, also when it fails. 7 of 10 are used this month.`);
  const open = { ...month, limit: null, remaining: null };
  expect(beforeStartLine({ ...price, month: open })).toBe(`${uses} It counts as one metered run, also when it fails. 7 were used this month.`);
  expect(monthIsFull(open)).toBe(false);
  const here = { ...price, service: null, month: null };
  expect(beforeStartLine(here)).toBe('The model runs on this computer, so an attempt costs nothing.');
  expect(monthIsFull(null)).toBe(false);
});

test('a month without a run left says so in place of a price', () => {
  const month = { month: '2026-12', units: 1, reservedUnits: 1_000, limit: 1_000, remaining: 0 };
  expect(monthIsFull(month)).toBe(true);
  const sentence = 'All 1,000 metered runs of this month are used, so no attempt can start. The count begins again next month.';
  expect(beforeStartLine({ most: [], mostUsd: null, service: 'Anthropic', month })).toBe(sentence);
});
