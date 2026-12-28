// SPDX-License-Identifier: Apache-2.0
import { beforeAll, expect, test } from 'vitest';
import { contentTexts } from '../texts/texts.ts';
import { articleSections, endOfArticle, hasVideo, videoFacts, videoLine, withVideo } from './videos.ts';

beforeAll(() => contentTexts.load());

const address = 'https://www.youtube.com/watch?v=dQw4w9WgXcQ';

test('a video line keeps its title as link text, with brackets escaped', () => {
  expect(videoLine({ title: 'Reminders [part 1]', address })).toBe(`[Reminders \\[part 1\\]](${address})`);
  expect(videoLine({ title: 'C:\\clips', address })).toBe(`[C:\\\\clips](${address})`);
  expect(hasVideo(`See [x](${address})`, { videoId: 'dQw4w9WgXcQ' })).toBe(true);
  expect(hasVideo('No video here.', { videoId: 'dQw4w9WgXcQ' })).toBe(false);
});

test('a video shows what is known about it', () => {
  const known = { channel: 'Salon Owners Club', length: '12:04', views: 48_210, published: '2 years ago' };
  expect(videoFacts(known)).toBe('Salon Owners Club · 12:04 · 48,210 views · 2 years ago');
  const unknown = { channel: null, length: null, views: null, published: null };
  expect(videoFacts(unknown)).toBe('');
  expect(videoFacts({ ...unknown, views: 0 })).toBe('0 views');
  expect(videoFacts({ ...unknown, views: 1 })).toBe('1 view');
});

const article =
  'Intro line.\n\n## Reminders\n\nSend them.\n\n### Timing\n\nA day before.\n\n```\n## not a heading\n```\n\n' +
  '## Deposits\n\nTake one.\n\n# Appendix\n\nNotes.\n';

test('sections are the second-level headings outside code', () => {
  expect(articleSections(article)).toEqual(['Reminders', 'Deposits']);
  expect(articleSections('No headings here.')).toEqual([]);
  expect(articleSections('## Closed ##\n\n#Not one\n\n   ## Moved in')).toEqual(['Closed', 'Moved in']);
});

test('a block of code ends only at a fence of its own kind and length', () => {
  const longer = '````md\n```\n## inside\n```\n````\n\n## Outside';
  expect(articleSections(longer)).toEqual(['Outside']);
  expect(articleSections('~~~\n```\n## inside\n~~~\n## Outside')).toEqual(['Outside']);
  expect(articleSections('```\n## inside\n```js\n## still inside\n```\n## Outside')).toEqual(['Outside']);
  expect(articleSections('```code``` in a line\n## Outside')).toEqual(['Outside']);
});

test('a video goes at the end of the chosen section, or at the end of the article', () => {
  const line = '[V](https://youtu.be/dQw4w9WgXcQ)';
  const inReminders = article.replace('```\n\n## Deposits', `\`\`\`\n\n${line}\n\n## Deposits`);
  expect(withVideo(article, line, 0)).toBe(inReminders);
  const inDeposits = article.replace('Take one.\n\n# Appendix', `Take one.\n\n${line}\n\n# Appendix`);
  expect(withVideo(article, line, 1)).toBe(inDeposits);
  expect(withVideo(article, line, endOfArticle)).toBe(`${article}\n${line}\n`);
  expect(withVideo('Only text.', line, 0)).toBe(`Only text.\n\n${line}`);
});
