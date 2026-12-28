// SPDX-License-Identifier: Apache-2.0
import { beforeAll, expect, test } from 'vitest';
import { operationName, platformName } from './names.ts';
import { researchTexts } from './texts/texts.ts';

beforeAll(() => researchTexts.load());

test('each operation has the name of the old app, and an unknown one reads as its id', () => {
  const names = {
    audit: 'Page audit',
    keywords: 'Keyword research',
    rank: 'Rank tracking',
    'local-grid': 'Local map grid',
    backlinks: 'Backlink profile',
    domain: 'Domain research',
    answers: 'Answer visibility',
    'market-sources': 'Market source domains',
    'market-history': 'Monthly source mentions',
    performance: 'Search performance',
    traffic: 'Site traffic',
    videos: 'Video search',
    'page-speed-lab': 'page speed lab',
  };
  expect(Object.keys(names).map(operationName)).toEqual(Object.values(names));
});

test('an answer index is named by its platform', () => {
  expect(['google', 'chat_gpt', 'other'].map(platformName)).toEqual(['Google AI Overviews', 'ChatGPT', 'other']);
});
