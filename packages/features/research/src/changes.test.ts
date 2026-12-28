// SPDX-License-Identifier: Apache-2.0
import type { Observation } from '@ever-pinler/runtime-api-client/api';
import { expect, test } from 'vitest';
import { changesOf } from './changes.ts';

const finding = (label: string, value: Observation['value'], url?: string): Observation => ({ kind: 'page-check', label, value, url });

test('a finding with the same values in both runs did not change', () => {
  expect(changesOf([finding('Title', 'Menu')], [finding('Title', 'Menu')])).toEqual([]);
});

test('a finding is the same one when its kind, name and address are', () => {
  const [first, second] = ['https://example.com/a', 'https://example.com/b'];
  const changes = changesOf([finding('Words', 200, first), finding('Words', 90, second)], [finding('Words', 210, first), finding('Words', 90, second)]);
  expect(changes.map(({ observation, before, after }) => [observation.url, before, after])).toEqual([[first, [200], [210]]]);
});

test('a finding of one run only stands with nothing on the other side', () => {
  const changes = changesOf([finding('Description', null)], [finding('Title', 'Menu')]);
  expect(changes.map(({ observation, before, after }) => [observation.label, before, after])).toEqual([
    ['Description', [null], []],
    ['Title', [], ['Menu']],
  ]);
});

test('each value of a finding a run holds more than once counts, in its order', () => {
  const changes = changesOf([finding('Rank', 3), finding('Rank', 8)], [finding('Rank', 8), finding('Rank', 3)]);
  expect(changes[0]).toMatchObject({ before: [3, 8], after: [8, 3] });
});
