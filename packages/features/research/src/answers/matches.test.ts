// SPDX-License-Identifier: Apache-2.0
import type { Observation } from '@ever-pinler/runtime-api-client/api';
import { beforeAll, expect, test } from 'vitest';
import { researchTexts } from '../texts/texts.ts';
import { matchesOf } from './matches.ts';

beforeAll(() => researchTexts.load());

const finding = (made: Partial<Observation>): Observation => ({ kind: 'keyword', label: 'A finding', value: 1, ...made });
const runs = [
  { id: 'run-1', observations: [finding({ label: 'Harbor cafe', value: 1900 }), finding({ label: 'Opening hours', value: 'none near the HARBOR' })] },
  { id: 'run-2', observations: [finding({ label: 'Menu', value: null }), finding({ label: 'A guide', value: null, url: 'https://guide.example.com/harbor' })] },
];

test('words are found in the label, the value and the source of a finding, in the order of the runs', () => {
  expect(matchesOf(runs, ' harbor ', 8)).toEqual([
    { id: 'run-1 1', path: '/runs/run-1#finding-1', label: 'Harbor cafe', value: 'Keyword · 1,900' },
    { id: 'run-1 2', path: '/runs/run-1#finding-2', label: 'Opening hours', value: 'Keyword · none near the HARBOR' },
    { id: 'run-2 2', path: '/runs/run-2#finding-2', label: 'A guide', value: 'Keyword · Unavailable' },
  ]);
});

test('no more than asked for are named, and long words are cut', () => {
  expect(matchesOf(runs, 'harbor', 1)).toHaveLength(1);
  const [match] = matchesOf([{ id: 'run-3', observations: [finding({ label: 'harbor '.repeat(40), value: 'x'.repeat(400) })] }], 'harbor', 8);
  expect(match?.label).toHaveLength(100);
  expect(match?.value).toBe(`Keyword · ${'x'.repeat(180)}`);
});
