import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  articleSections, endOfArticle, includesVideo, videoCapability, videoFacts, videoLine, videoLookupPath, videoOptionsPath, withVideo,
} from '../src/lib/videos.ts';
import { capableProvider } from '../src/lib/models.ts';

const provider = (id, fields) => ({ id, name: id, capabilities: ['rank'], configured: true, ...fields });

test('the video search uses the first connected and enabled provider that can search videos', () => {
  const providers = [provider('a'), provider('b', { capabilities: ['videos'], configured: false }),
    provider('c', { capabilities: ['videos'], enabled: false }), provider('d', { capabilities: ['rank', 'videos'] }),
    provider('e', { capabilities: ['videos'] })];
  assert.equal(capableProvider(providers, videoCapability).id, 'd');
  assert.equal(capableProvider(providers.slice(0, 3), videoCapability), null);
});

test('video paths carry the run and the pasted address', () => {
  assert.equal(videoOptionsPath('p1', 'r1'), 'projects/p1/content/video-options?run=r1');
  assert.equal(videoLookupPath('p1', ' https://youtu.be/dQw4w9WgXcQ?t=4&x=1 '),
    'projects/p1/content/video-lookup?url=https%3A%2F%2Fyoutu.be%2FdQw4w9WgXcQ%3Ft%3D4%26x%3D1');
});

test('a video line keeps its title as link text, with brackets escaped', () => {
  assert.equal(videoLine({ title: 'Reminders [part 1]', address: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ' }),
    '[Reminders \\[part 1\\]](https://www.youtube.com/watch?v=dQw4w9WgXcQ)');
  assert.equal(includesVideo('See [x](https://www.youtube.com/watch?v=dQw4w9WgXcQ)', { videoId: 'dQw4w9WgXcQ' }), true);
  assert.equal(videoFacts({ channel: 'Salon Owners Club', length: '12:04', views: 48210, published: '2 years ago' }),
    'Salon Owners Club · 12:04 · 48,210 views · 2 years ago');
  assert.equal(videoFacts({ channel: null, length: null, views: null, published: null }), '');
});

const article = 'Intro line.\n\n## Reminders\n\nSend them.\n\n### Timing\n\nA day before.\n\n```\n## not a heading\n```\n\n'
  + '## Deposits\n\nTake one.\n\n# Appendix\n\nNotes.\n';

test('sections are the second-level headings outside code', () => {
  assert.deepEqual(articleSections(article), ['Reminders', 'Deposits']);
  assert.deepEqual(articleSections('No headings here.'), []);
});

test('a video goes at the end of the chosen section, or at the end of the article', () => {
  const line = '[V](https://youtu.be/dQw4w9WgXcQ)';
  assert.equal(withVideo(article, line, 0), article.replace('```\n\n## Deposits', '```\n\n' + line + '\n\n## Deposits'));
  assert.equal(withVideo(article, line, 1), article.replace('Take one.\n\n# Appendix', 'Take one.\n\n' + line + '\n\n# Appendix'));
  assert.equal(withVideo(article, line, endOfArticle), article + '\n' + line + '\n');
  assert.equal(withVideo('Only text.', line, 0), 'Only text.\n\n' + line);
});
