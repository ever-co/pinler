import assert from 'node:assert/strict';
import test from 'node:test';
import { changeText, countText, measuredLine, rankText } from '../src/lib/authority.ts';

const reading = {
  runId: 'r1',
  providerId: 'dataforseo',
  measuredAt: '2026-12-08T10:15:00.000Z',
  rank: 240,
  rankScale: [0, 1000],
  referringDomains: 65,
};

test('the rank reads against its scale, and a rank without one is not reported', () => {
  assert.equal(rankText(reading), '240 / 1000');
  assert.equal(rankText({ ...reading, rank: null, rankScale: null }), 'Not reported');
  assert.equal(rankText({ ...reading, rankScale: null }), 'Not reported');
});

test('a missing count says so instead of showing zero', () => {
  assert.equal(countText(65), '65');
  assert.equal(countText(0), '0');
  assert.equal(countText(null), 'Not reported');
});

test('a change carries its sign, and no comparison shows a dash', () => {
  assert.equal(changeText(30), '+30');
  assert.equal(changeText(-4), '-4');
  assert.equal(changeText(0), '0');
  assert.equal(changeText(null), '—');
  assert.equal(changeText(undefined), '—');
});

test('the measurement line names the site, the day and the supplier', () => {
  const authority = { site: 'example.org', latest: reading, previous: null, change: null };
  assert.equal(measuredLine(authority), 'example.org, measured on 2026-12-08 by dataforseo.');
  assert.equal(measuredLine(authority, 'DataForSEO'), 'example.org, measured on 2026-12-08 by DataForSEO.');
});
