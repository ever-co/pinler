import assert from 'node:assert/strict';
import { test } from 'node:test';
import { toolHeight, toolLine, toolRuns, toolWritingFinished, toolWritingLine, toolWritingShown, toolWritingTokens,
  toolWritingUnderway } from '../src/lib/article-tools.ts';

test('a tool height is whole pixels in range, and empty takes the default', () => {
  assert.equal(toolHeight(''), 480);
  assert.equal(toolHeight(' 520 '), 520);
  assert.equal(toolHeight('120'), 120);
  assert.equal(toolHeight('2000'), 2000);
  for (const value of ['119', '2001', '12.5', '-300', 'tall']) assert.equal(toolHeight(value), null, value);
});

test('a tool runs in the workspace only while none of its checks is marked to fix', () => {
  assert.equal(toolRuns([]), true);
  assert.equal(toolRuns([{ code: 'tool-form', severity: 'warning' }, { code: 'too-short', severity: 'blocking' }]), true);
  assert.equal(toolRuns([{ code: 'tool-navigation', severity: 'blocking' }]), false);
});

test('a tool reads as its name and height', () => {
  assert.equal(toolLine({ title: 'No-show cost calculator', height: 480 }), 'No-show cost calculator · 480 pixels high');
});

const job = (fields) => ({ state: 'done', writerId: 'claude', savedRevision: 3, finishedAt: '2026-12-08T10:00:00.000Z',
  inputTokens: 1200, outputTokens: 2400, ...fields });
const writers = [{ id: 'claude', name: 'Claude' }];

test('a tool being written is followed until it stops, then the list is read again', () => {
  assert.equal(toolWritingUnderway(null), false);
  assert.equal(toolWritingUnderway(job({ state: 'queued' })), true);
  assert.equal(toolWritingUnderway(job({ state: 'running' })), true);
  assert.equal(toolWritingUnderway(job({ state: 'failed' })), false);
  const running = { toolWriting: job({ state: 'running' }) };
  assert.equal(toolWritingFinished(running, { toolWriting: job() }), true);
  assert.equal(toolWritingFinished(running, { toolWriting: job({ state: 'failed' }) }), true);
  assert.equal(toolWritingFinished(running, running), false);
  assert.equal(toolWritingFinished(undefined, { toolWriting: job() }), false);
  assert.equal(toolWritingFinished({ toolWriting: null }, { toolWriting: job() }), false);
});

test('a finished attempt shows until the article moves past it', () => {
  const article = { revision: 3, updatedAt: '2026-12-08T10:00:00.000Z' };
  assert.equal(toolWritingShown(job({ state: 'running', finishedAt: null }), { ...article, revision: 7 }), true);
  assert.equal(toolWritingShown(job(), article), true);
  assert.equal(toolWritingShown(job(), { ...article, revision: 4 }), false);
  const failed = job({ state: 'failed', savedRevision: null });
  assert.equal(toolWritingShown(failed, article), true);
  assert.equal(toolWritingShown(failed, { ...article, updatedAt: '2026-12-08T10:05:00.000Z' }), false);
  assert.equal(toolWritingShown({ ...failed, finishedAt: null }, article), false);
});

test('the tool writing line names the model and what comes next', () => {
  assert.equal(toolWritingLine(job({ state: 'queued' }), writers), 'Claude starts on the tool in a moment.');
  assert.equal(toolWritingLine(job({ state: 'running' }), writers), 'Claude is writing the tool. This takes a minute or two.');
  assert.equal(toolWritingLine(job(), writers), 'Claude wrote the tool in version 3. Try it here, then approve the article.');
  assert.equal(toolWritingLine(job({ savedRevision: null }), []), 'The writing model wrote the tool.');
  assert.equal(toolWritingLine(job({ state: 'failed' }), writers), 'The last attempt to write the tool failed.');
});

test('tokens show only as the model account reported them', () => {
  assert.equal(toolWritingTokens(job()), 'It used 3,600 tokens on your model account.');
  assert.equal(toolWritingTokens(job({ outputTokens: null })), 'It used 1,200 tokens on your model account.');
  assert.equal(toolWritingTokens(job({ inputTokens: null, outputTokens: null })), null);
});
