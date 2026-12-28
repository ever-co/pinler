import assert from 'node:assert/strict';
import { test } from 'node:test';
import { describeProvider, planMetering, runProvider, transcriptText, transcriptTextLimit } from '../dist/index.js';

const project = { tenantId: 'fixture', credentials: { apiKey: 'fixture' }, domain: 'slotwise.example.com', market: 'GB',
  language: 'en' };
const watch = 'https://www.youtube.com/watch?v=dQw4w9WgXcQ';
const oembed = { title: 'How salons stopped no-shows', author_name: 'Salon Owners Club',
  author_url: 'https://www.youtube.com/@salonowners' };
const transcript = {
  search_metadata: { id: 'transcript-read', status: 'Success', created_at: '2026-12-08 09:00:00 UTC' },
  transcript: [
    { start_ms: 240, snippet: 'Welcome back to the channel.', start_time_text: '0:00' },
    { start_ms: 4000, snippet: '  Today we talk\nabout deposits. ' },
    { start_ms: 61000, snippet: 'Ask for ten pounds at booking.' },
    { start_ms: 62000, snippet: '' },
    { start_ms: 125000, snippet: 'Send a reminder the day before.' },
  ],
  chapters: [
    { chapter: 'Reminders', start_ms: 120000, start_time_text: '2:00' },
    { chapter: 'Deposits', start_ms: 60000, start_time_text: '1:00' },
  ],
};

function supplier(t, answers) {
  const sent = [];
  t.mock.method(globalThis, 'fetch', async url => {
    const address = new URL(url);
    sent.push(address.hostname === 'serpapi.com' ? Object.fromEntries(address.searchParams) : address.pathname);
    if (address.hostname === 'www.youtube.com') return answers.oembed ?? Response.json(oembed);
    return Response.json(answers.transcript ?? transcript);
  });
  return sent;
}

test('a transcript read is one metered search for a YouTube video', () => {
  const { operations } = describeProvider('serpapi', project);
  assert.equal(operations.transcript.metered, true);
  assert.deepEqual(operations.transcript.fields.map(field => field.name), ['video', 'language']);
  assert.deepEqual(planMetering('serpapi', 'transcript', { video: watch }), { meteredRuns: 1, plannedCalls: null, units: 1 });
});

test('a transcript keeps what the video says by chapter, with its title, channel and receipt', async t => {
  const sent = supplier(t, {});
  const { observations } = await runProvider('serpapi', 'transcript', { video: 'https://youtu.be/dQw4w9WgXcQ' }, project);
  assert.deepEqual(sent, ['/oembed', { engine: 'youtube_video_transcript', v: 'dQw4w9WgXcQ', language_code: 'en',
    api_key: 'fixture' }]);
  assert.equal(observations.length, 1);
  const [read] = observations;
  assert.deepEqual([read.kind, read.label, read.url, read.value], ['video-transcript', 'How salons stopped no-shows', watch, 24]);
  assert.equal(read.details.text, 'Welcome back to the channel. Today we talk about deposits.\n\nDeposits\nAsk for ten pounds '
    + 'at booking.\n\nReminders\nSend a reminder the day before.');
  assert.deepEqual([read.details.videoId, read.details.channel, read.details.channelUrl, read.details.language,
    read.details.truncated, read.details.supplierSearchId, read.details.observedAt],
    ['dQw4w9WgXcQ', 'Salon Owners Club', 'https://www.youtube.com/@salonowners', 'en', false, 'transcript-read',
      '2026-12-08T09:00:00Z']);
});

test('a video kept off other sites, one without captions or a bad address is refused', async t => {
  const withheld = supplier(t, { oembed: new Response('', { status: 403 }) });
  await assert.rejects(runProvider('serpapi', 'transcript', { video: watch }, project), /does not let other sites show it/);
  assert.deepEqual(withheld, ['/oembed']);
  t.mock.restoreAll();
  supplier(t, { transcript: { search_metadata: { status: 'Success' }, error: 'No transcript found.' } });
  await assert.rejects(runProvider('serpapi', 'transcript', { video: watch }, project), /found no captions for this video/);
  t.mock.restoreAll();
  supplier(t, { transcript: { search_metadata: { status: 'Success' }, transcript: [{ snippet: ' ' }] } });
  await assert.rejects(runProvider('serpapi', 'transcript', { video: watch }, project), /no captions Pinler can read/);
  await assert.rejects(runProvider('serpapi', 'transcript', { video: 'https://example.com/video' }, project),
    /Paste the address of a YouTube video/);
});

test('a long transcript is cut on a whole word at the limit', () => {
  const words = Array.from({ length: 4000 }, (_, index) => ({ start_ms: index, snippet: 'word' + index }));
  const { text, truncated } = transcriptText({ transcript: words });
  assert.equal(truncated, true);
  assert.ok(text.length <= transcriptTextLimit);
  assert.match(text, /word\d+$/);
  assert.ok(words.some(word => text.endsWith(' ' + word.snippet)));
});
