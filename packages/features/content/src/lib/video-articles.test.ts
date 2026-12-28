// SPDX-License-Identifier: Apache-2.0
import { beforeAll, expect, test } from 'vitest';
import { contentTexts } from '../texts/texts.ts';
import { transcriptFacts } from './video-articles.ts';

beforeAll(() => contentTexts.load());

test('a video read names its channel and how much of it the writer gets', () => {
  const whole = { channel: 'Salon Owners Club', words: 1240, truncated: false };
  expect(transcriptFacts(whole)).toBe('Salon Owners Club · 1,240 words read');
  const long = { channel: null, words: 2600, truncated: true };
  expect(transcriptFacts(long)).toBe('long video, the writer gets its first 2,600 words');
});
