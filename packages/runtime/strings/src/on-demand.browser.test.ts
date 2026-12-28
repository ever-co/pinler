// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { defineTexts } from './index.ts';

const sampleFile = 'on-demand.sample.ts';

function fetchedSamples(): string[] {
  const names = performance.getEntriesByType('resource').map((entry) => entry.name);
  return names.filter((name) => name.includes(sampleFile));
}

// As `packages/shell/src/app.tsx` loads the texts of the frame before it draws, and a feature's view loads its own.
const frameTexts = defineTexts('frame', { en: async () => ({ default: { projects: 'projects' } }) });
const featureTexts = defineTexts('sample', { en: () => import('./on-demand.sample.ts') });

test('a feature catalogue is fetched with its feature, never with the first load', async () => {
  await frameTexts.load();
  expect(frameTexts.text('projects')).toBe('projects');
  expect(fetchedSamples()).toEqual([]);
  await featureTexts.load();
  expect(fetchedSamples()).toHaveLength(1);
  expect(featureTexts.text('greeting')).toBe('hello from a feature');
});
