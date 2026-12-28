import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readVideo, VideoLookupError } from '../dist/index.js';

function answering(t, status, payload) {
  return t.mock.method(globalThis, 'fetch', async () => {
    if (status !== 200) return new Response('Not Found', { status });
    return Response.json(payload);
  });
}

test('a pasted video address gives its title and channel, asked for by its plain watch address', async t => {
  const calls = answering(t, 200, { type: 'video', title: ' Reminder texts that work ', author_name: 'Salon Owners Club',
    author_url: 'https://www.youtube.com/@salonowners', thumbnail_url: 'https://tracker.example/pixel.gif' });
  const video = await readVideo(' https://youtu.be/dQw4w9WgXcQ?t=42 ');
  assert.deepEqual(video, { videoId: 'dQw4w9WgXcQ', address: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ',
    title: 'Reminder texts that work', channel: 'Salon Owners Club', channelUrl: 'https://www.youtube.com/@salonowners',
    thumbnail: 'https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg' });
  const [request, init] = calls.mock.calls[0].arguments;
  assert.equal(request.origin + request.pathname, 'https://www.youtube.com/oembed');
  assert.equal(request.searchParams.get('url'), 'https://www.youtube.com/watch?v=dQw4w9WgXcQ');
  assert.equal(init.redirect, 'error');
});

test('an address that is no YouTube video is refused before any request', async t => {
  const calls = answering(t, 200, {});
  for (const address of ['https://vimeo.com/123456', 'https://www.youtube.com/channel/UC1234567890', 'not an address']) {
    await assert.rejects(readVideo(address), error => error instanceof VideoLookupError && !error.unavailable);
  }
  assert.equal(calls.mock.callCount(), 0);
});

test('a private, missing or unreachable video says which, and only an outage counts as unavailable', async t => {
  for (const [status, pattern, unavailable] of [[401, /does not let other sites/, false], [404, /no public video/, false],
    [503, /HTTP 503/, true]]) {
    t.mock.restoreAll();
    answering(t, status);
    await assert.rejects(readVideo('https://www.youtube.com/watch?v=dQw4w9WgXcQ'),
      error => pattern.test(error.message) && error.unavailable === unavailable);
  }
  t.mock.restoreAll();
  t.mock.method(globalThis, 'fetch', async () => { throw new TypeError('fetch failed'); });
  await assert.rejects(readVideo('https://www.youtube.com/watch?v=dQw4w9WgXcQ'), error => error.unavailable === true);
});
