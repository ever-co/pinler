import assert from 'node:assert/strict';
import { test } from 'node:test';
import { describeProvider, planMetering, runProvider } from '../dist/index.js';

const project = { tenantId: 'fixture', credentials: { apiKey: 'fixture' }, domain: 'slotwise.example.com', market: 'GB',
  language: 'en' };

test('a video search is one metered search on the video engine', () => {
  const { operations } = describeProvider('serpapi', project);
  assert.equal(operations.videos.metered, true);
  assert.deepEqual(planMetering('serpapi', 'videos', { query: 'salon reminders' }), { meteredRuns: 1, plannedCalls: null, units: 1 });
});

test('video results keep their channel, length and receipt, and skip rows that are no YouTube video', async t => {
  const sent = [];
  t.mock.method(globalThis, 'fetch', url => {
    sent.push(Object.fromEntries(new URL(url).searchParams));
    return Response.json({
      search_metadata: { id: 'video-search', status: 'Success', created_at: '2026-12-08 09:00:00 UTC' },
      video_results: [
        { title: 'Reminder texts that work', link: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ', length: '12:04',
          published_date: '2 years ago', views: 48210, thumbnail: { static: 'https://tracker.example/pixel.gif' },
          channel: { name: 'Salon Owners Club', link: 'https://www.youtube.com/@salonowners' } },
        { title: 'A playlist', link: 'https://www.youtube.com/playlist?list=PL123' },
        { title: '', link: 'https://www.youtube.com/watch?v=aaaaaaaaaaa' },
        { title: 'Deposits for salons', link: 'https://www.youtube.com/shorts/bbbbbbbbbbb', length: 'soon',
          channel: { name: ' ', link: 'javascript:alert(1)' } },
      ],
    });
  });
  const { observations } = await runProvider('serpapi', 'videos', { query: ' salon reminders ' }, project);
  assert.deepEqual(sent, [{ engine: 'youtube', search_query: 'salon reminders', hl: 'en', gl: 'gb', api_key: 'fixture' }]);
  const [summary, first, second] = observations;
  assert.deepEqual([summary.kind, summary.label, summary.value], ['video-search', 'salon reminders', 2]);
  assert.equal(summary.details.supplierSearchId, 'video-search');
  assert.equal(summary.details.observedAt, '2026-12-08T09:00:00Z');
  assert.deepEqual([first.kind, first.label, first.value, first.url], ['video', 'Reminder texts that work', 1,
    'https://www.youtube.com/watch?v=dQw4w9WgXcQ']);
  assert.deepEqual(first.details, { videoId: 'dQw4w9WgXcQ', channel: 'Salon Owners Club',
    channelUrl: 'https://www.youtube.com/@salonowners', length: '12:04', published: '2 years ago', views: 48210,
    thumbnail: 'https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg' });
  assert.deepEqual([second.value, second.url, second.details.channel, second.details.channelUrl, second.details.length],
    [2, 'https://www.youtube.com/watch?v=bbbbbbbbbbb', null, null, null]);
});

test('a video search refuses an empty or long phrase before any request, and a failed search says so', async t => {
  const calls = t.mock.method(globalThis, 'fetch', () => Response.json({ search_metadata: { status: 'Error' }, error: 'Quota' }));
  await assert.rejects(runProvider('serpapi', 'videos', { query: '  ' }, project));
  await assert.rejects(runProvider('serpapi', 'videos', { query: 'a'.repeat(201) }, project));
  assert.equal(calls.mock.callCount(), 0);
  await assert.rejects(runProvider('serpapi', 'videos', { query: 'salon', country: 'US' }, project), /video search/);
  assert.equal(new URL(calls.mock.calls[0].arguments[0]).searchParams.get('gl'), 'us');
});
