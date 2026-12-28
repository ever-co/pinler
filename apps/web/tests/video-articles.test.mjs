import assert from 'node:assert/strict';
import { test } from 'node:test';
import { transcriptFacts, transcriptOptionPath } from '../src/lib/video-articles.ts';

test('a video read names its channel and how much of it the writer gets', () => {
  assert.equal(transcriptFacts({ channel: 'Salon Owners Club', words: 1240, truncated: false }),
    'Salon Owners Club · 1,240 words read');
  assert.equal(transcriptFacts({ channel: null, words: 2600, truncated: true }),
    'long video, the writer gets its first 2,600 words');
});

test('the transcript path addresses the project and the reading', () => {
  assert.equal(transcriptOptionPath('p1', 'r 1'), 'projects/p1/content/transcript-options?run=r%201');
});
