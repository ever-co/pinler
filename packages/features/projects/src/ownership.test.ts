// SPDX-License-Identifier: Apache-2.0
import type { ProjectOwnership } from '@ever-pinler/runtime-api-client/api';
import { beforeAll, expect, test } from 'vitest';
import golden from '../../../../tests/golden/projects/ownership-sentence.json';
import { notLooked, ownershipSummary } from './ownership.ts';
import { projectTexts } from './texts/texts.ts';

interface Case {
  input: [ProjectOwnership];
  output: string;
}

beforeAll(() => projectTexts.load());

// The answers of the old app, recorded from its own rule.
const cases = golden.cases as Case[];

test('the summary says how the site was proven or what the last check found', () => {
  expect(cases.length).toBeGreaterThan(5);
  for (const { input, output } of cases) expect(ownershipSummary(...input)).toBe(output);
});

test('a proof the last check could not look at stands, with the day it was last seen', () => {
  const proven = {
    ...cases[0]!.input[0],
    verified: true,
    checkedAt: '2026-03-09T09:00:00.000Z',
    lastSeenAt: '2026-03-02T09:00:00.000Z',
  };
  expect(notLooked(proven)).toBe(
    'The last check, on Mar 9, 2026, could not look, so your proof stays. A check last saw it on Mar 2, 2026.',
  );
  expect(notLooked({ ...proven, lastSeenAt: proven.checkedAt })).toBeNull();
  expect(notLooked({ ...proven, verified: false, lastSeenAt: null })).toBeNull();
});
