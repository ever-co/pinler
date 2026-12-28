// SPDX-License-Identifier: Apache-2.0
import { beforeAll, expect, test } from 'vitest';
import { contentTexts } from '../texts/texts.ts';
import {
  type ToolWriting,
  toolCodeLine,
  toolHeight,
  toolLine,
  toolPageAddress,
  toolRuns,
  toolWritingFinished,
  toolWritingLine,
  toolWritingShown,
  toolWritingTokens,
} from './article-tools.ts';
import { writingUnderway } from './writing.ts';

beforeAll(() => contentTexts.load());

test('a tool height is whole pixels in range, and empty takes the default', () => {
  expect(toolHeight('')).toBe(480);
  expect(toolHeight(' 520 ')).toBe(520);
  expect(toolHeight('120')).toBe(120);
  expect(toolHeight('2000')).toBe(2000);
  for (const value of ['119', '2001', '12.5', '-300', 'tall']) expect(toolHeight(value), value).toBeUndefined();
});

test('a tool runs in the workspace only while none of its checks is marked to fix', () => {
  expect(toolRuns([])).toBe(true);
  expect(toolRuns([{ code: 'tool-form', severity: 'warning' }, { code: 'too-short', severity: 'blocking' }])).toBe(true);
  expect(toolRuns([{ code: 'tool-navigation', severity: 'blocking' }])).toBe(false);
});

test('a tool reads as its name, its height and who wrote it', () => {
  const tool = { title: 'No-show cost calculator', height: 480 };
  expect(toolLine(tool, 'agent')).toBe('No-show cost calculator · 480 pixels high · written by your agent');
  expect(toolLine(tool, 'manual')).toBe('No-show cost calculator · 480 pixels high · written by you');
  expect(toolLine(tool, null)).toBe('No-show cost calculator · 480 pixels high');
  expect(toolCodeLine(12_345)).toBe('Code of the tool, 12,345 characters');
  expect(toolCodeLine(1)).toBe('Code of the tool, 1 character');
});

test('a tool runs at the address of the version a person read', () => {
  expect(toolPageAddress('p1', { id: 'a1', revision: 3 })).toBe('/api/v1/projects/p1/content/articles/a1/tool/page?revision=3');
});

const job = (fields: Partial<ToolWriting> = {}): ToolWriting => ({
  state: 'done',
  writerId: 'claude',
  savedRevision: 3,
  finishedAt: '2026-12-08T10:00:00.000Z',
  inputTokens: 1200,
  outputTokens: 2400,
  ...fields,
});
const writers = [{ id: 'claude', name: 'Claude' }];

test('a tool being written is followed until it stops, then the list is read again', () => {
  expect(writingUnderway(null)).toBe(false);
  expect(writingUnderway(job({ state: 'queued' }))).toBe(true);
  expect(writingUnderway(job({ state: 'running' }))).toBe(true);
  expect(writingUnderway(job({ state: 'failed' }))).toBe(false);
  const running = { toolWriting: job({ state: 'running' }) };
  expect(toolWritingFinished(running, { toolWriting: job() })).toBe(true);
  expect(toolWritingFinished(running, { toolWriting: job({ state: 'failed' }) })).toBe(true);
  expect(toolWritingFinished(running, running)).toBe(false);
  expect(toolWritingFinished(undefined, { toolWriting: job() })).toBe(false);
  expect(toolWritingFinished({ toolWriting: null }, { toolWriting: job() })).toBe(false);
});

test('a finished attempt shows until the article moves past it', () => {
  const article = { revision: 3, updatedAt: '2026-12-08T10:00:00.000Z' };
  expect(toolWritingShown(job({ state: 'running', finishedAt: null }), { ...article, revision: 7 })).toBe(true);
  expect(toolWritingShown(job(), article)).toBe(true);
  expect(toolWritingShown(job(), { ...article, revision: 4 })).toBe(false);
  const failed = job({ state: 'failed', savedRevision: null });
  expect(toolWritingShown(failed, article)).toBe(true);
  expect(toolWritingShown(failed, { ...article, updatedAt: '2026-12-08T10:05:00.000Z' })).toBe(false);
  expect(toolWritingShown({ ...failed, finishedAt: null }, article)).toBe(false);
});

test('the tool writing line names the model and what comes next', () => {
  expect(toolWritingLine(job({ state: 'queued' }), writers)).toBe('Claude starts on the tool in a moment.');
  expect(toolWritingLine(job({ state: 'running' }), writers)).toBe('Claude is writing the tool. This takes a minute or two.');
  expect(toolWritingLine(job(), writers)).toBe('Claude wrote the tool in version 3. Try it here, then approve the article.');
  expect(toolWritingLine(job({ savedRevision: null }), [])).toBe('The writing model wrote the tool.');
  expect(toolWritingLine(job({ state: 'failed' }), writers)).toBe('The last attempt to write the tool failed.');
});

test('tokens show only as the model account reported them', () => {
  expect(toolWritingTokens(job())).toBe('It used 3,600 tokens on your model account.');
  expect(toolWritingTokens(job({ outputTokens: null }))).toBe('It used 1,200 tokens on your model account.');
  expect(toolWritingTokens(job({ inputTokens: null, outputTokens: null }))).toBeUndefined();
});
