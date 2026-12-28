import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { test } from 'node:test';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { runs } from '../dist/schema.js';

async function start(t) {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, body, token = alpha) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body) });
    return { status: response.status, body: await response.json() };
  }
  const project = (await request('POST', '/projects', { name: 'Slotwise', domain: 'slotwise.example.com' })).body;
  return { app, request, beta, project, path: '/projects/' + project.id + '/content' };
}

async function seedRuns(app, projectId, list) {
  const rows = list.map(({ capability = 'keywords', status = 'completed', observations, project = projectId }) => ({
    projectId: project, providerId: 'dataforseo', capability, status, input: { keyword: 'seed' }, series: 's'.repeat(64),
    observations, completedAt: new Date() }));
  return app.get(ResearchDatabase).db.insert(runs).values(rows).returning();
}

test('content settings keep a revision and merge the fields sent', { timeout: 60000 }, async t => {
  const { request, beta, path } = await start(t);
  const empty = await request('GET', path + '/settings');
  assert.equal(empty.status, 200);
  assert.deepEqual([empty.body.revision, empty.body.paceCount, empty.body.pacePeriod, empty.body.autopilot], [0, 0, 'week', false]);
  assert.equal((await request('GET', path + '/settings', undefined, beta)).status, 404);
  assert.equal((await request('PUT', path + '/settings', { pacePeriod: 'year' })).status, 400);
  assert.equal((await request('PUT', path + '/settings', { paceCount: 101 })).status, 400);
  assert.equal((await request('PUT', path + '/settings', { tone: 'warm' })).status, 400);
  const first = await request('PUT', path + '/settings', { audience: ' Salon owners ', avoid: [' medical advice '],
    excludedCompetitors: ['Acme Booking', 'acme-booking.example'], paceCount: 3 });
  assert.equal(first.status, 200);
  assert.deepEqual([first.body.revision, first.body.audience, first.body.avoid, first.body.paceCount],
    [1, 'Salon owners', ['medical advice'], 3]);
  const same = await request('PUT', path + '/settings', { paceCount: 3 });
  assert.equal(same.body.revision, 1);
  const second = await request('PUT', path + '/settings', { pacePeriod: 'day', language: null });
  assert.deepEqual([second.body.revision, second.body.pacePeriod, second.body.paceCount, second.body.audience],
    [2, 'day', 3, 'Salon owners']);
});

test('content settings keep the nofollow choice and the sites that stay followed', { timeout: 60000 }, async t => {
  const { request, path } = await start(t);
  const empty = await request('GET', path + '/settings');
  assert.deepEqual([empty.body.nofollowExternalLinks, empty.body.followedDomains], [false, []]);
  const refused = await request('PUT', path + '/settings', { followedDomains: ['https://partner.example/'] });
  assert.equal(refused.status, 400);
  assert.match(JSON.stringify(refused.body), /Enter each site as a domain name/);
  assert.equal((await request('PUT', path + '/settings', { nofollowExternalLinks: 'yes' })).status, 400);
  const saved = await request('PUT', path + '/settings', { nofollowExternalLinks: true,
    followedDomains: [' Partner.Example ', 'docs.vendor.example'] });
  assert.equal(saved.status, 200);
  assert.deepEqual([saved.body.nofollowExternalLinks, saved.body.followedDomains],
    [true, ['partner.example', 'docs.vendor.example']]);
  const kept = await request('PUT', path + '/settings', { paceCount: 2 });
  assert.deepEqual([kept.body.nofollowExternalLinks, kept.body.followedDomains, kept.body.revision],
    [true, ['partner.example', 'docs.vendor.example'], 2]);
});

test('adding headlines inserts what passes and gives a reason for the rest', { timeout: 60000 }, async t => {
  const { request, beta, path } = await start(t);
  await request('PUT', path + '/settings', { avoid: ['medical advice'], excludedCompetitors: ['Acme Booking'] });
  const added = await request('POST', path + '/headlines', { headlines: [
    { headline: 'How to cut no-shows at a salon', brief: 'Use our 2026 reminder data.', keyword: 'salon no-shows' },
    { headline: 'Best booking apps for salons 2025' },
    { headline: 'Best booking apps for salons 2026' },
    { headline: 'how to cut NO-SHOWS at a salon!' },
    { headline: 'Salon pricing guide', slug: 'how-to-cut-no-shows-at-a-salon' },
    { headline: 'Medical advice for stylists' },
    { headline: 'Acme Booking alternatives' },
    { headline: '   ' },
    { headline: 'x'.repeat(161) },
    { headline: 'Gift cards', slug: 'Gift Cards' },
    { headline: 'Gift cards', tone: 'warm' },
    { headline: 'Gift cards', brief: 'b'.repeat(5001) },
    { headline: '日本語のタイトル' },
    { headline: 'Deposit policies', slug: 'deposits' },
    { headline: 'Deposit rules', slug: 'deposits' },
  ] });
  assert.equal(added.status, 200);
  assert.deepEqual(added.body.inserted.map(item => [item.headline, item.slug, item.state, item.origin]), [
    ['How to cut no-shows at a salon', 'how-to-cut-no-shows-at-a-salon', 'scheduled', 'added'],
    ['Best booking apps for salons 2025', 'best-booking-apps-for-salons-2025', 'scheduled', 'added'],
    ['Deposit policies', 'deposits', 'scheduled', 'added'],
  ]);
  assert.equal(added.body.inserted[0].brief, 'Use our 2026 reminder data.');
  assert.equal(added.body.inserted[0].textKey, undefined);
  assert.deepEqual(added.body.skipped.map(item => [item.index, item.code]), [
    [2, 'duplicate-in-request'], [3, 'duplicate-in-request'], [4, 'duplicate-in-request'], [5, 'avoided-topic'],
    [6, 'excluded-competitor'], [7, 'empty-headline'], [8, 'headline-too-long'], [9, 'invalid-slug'],
    [10, 'invalid-item'], [11, 'brief-too-long'], [12, 'invalid-slug'], [14, 'duplicate-in-request'],
  ]);
  assert.deepEqual(added.body.summary, { inserted: 3, skipped: 12 });

  const again = await request('POST', path + '/headlines', { headlines: [
    { headline: 'How to cut no-shows at a salon' }, { headline: 'Best booking apps for salons 2027' },
    { headline: 'Refund rules', slug: 'deposits' },
  ] });
  assert.deepEqual(again.body.skipped.map(item => item.code), ['duplicate-headline', 'duplicate-year-variant', 'duplicate-slug']);
  assert.equal((await request('POST', path + '/headlines', { headlines: [] })).status, 400);
  assert.equal((await request('POST', path + '/headlines', { headlines: Array(101).fill({ headline: 'a' }) })).status, 400);
  assert.equal((await request('POST', path + '/headlines', { headlines: [{ headline: 'Other tenant' }] }, beta)).status, 404);
});

test('the queue orders prioritized headlines first and decisions move them', { timeout: 60000 }, async t => {
  const { request, path } = await start(t);
  await request('PUT', path + '/settings', { paceCount: 2, pacePeriod: 'week', excludedCompetitors: ['Acme Booking'] });
  const added = (await request('POST', path + '/headlines', { headlines: [
    { headline: 'Deposit policies that customers accept' }, { headline: 'Reminder texts that work' },
    { headline: 'Waitlists for busy weeks' },
  ] })).body.inserted;
  const [deposits, reminders, waitlists] = added;
  const prioritized = await request('PATCH', path + '/headlines/' + waitlists.id, { prioritized: true, brief: 'Cover Fridays.' });
  assert.deepEqual([prioritized.body.prioritized, prioritized.body.brief], [true, 'Cover Fridays.']);
  const queue = await request('GET', path + '/queue');
  assert.deepEqual(queue.body.items.map(item => [item.position, item.headline]), [
    [1, 'Waitlists for busy weeks'], [2, 'Deposit policies that customers accept'], [3, 'Reminder texts that work'],
  ]);
  assert.deepEqual(queue.body.pace, { count: 2, period: 'week' });
  assert.deepEqual([queue.body.counts.scheduled, queue.body.counts.prioritized, queue.body.counts.declined], [3, 1, 0]);

  assert.equal((await request('PATCH', path + '/headlines/' + reminders.id, { headline: 'Deposit policies that customers accept' })).status, 409);
  assert.equal((await request('PATCH', path + '/headlines/' + reminders.id, { headline: 'Acme Booking reminders' })).status, 409);
  assert.equal((await request('PATCH', path + '/headlines/' + reminders.id, { slug: 'Not A Slug' })).status, 400);
  const renamed = await request('PATCH', path + '/headlines/' + reminders.id, { headline: 'Reminder texts that clients answer' });
  assert.deepEqual([renamed.status, renamed.body.slug], [200, 'reminder-texts-that-work']);

  const declined = await request('POST', path + '/headlines/' + deposits.id + '/decline');
  assert.deepEqual([declined.body.state, declined.body.prioritized], ['declined', false]);
  assert.equal((await request('POST', path + '/headlines/' + deposits.id + '/decline')).body.state, 'declined');
  assert.deepEqual((await request('GET', path + '/headlines?state=declined')).body.map(item => item.id), [deposits.id]);
  assert.equal((await request('GET', path + '/headlines?state=lost')).status, 400);

  const reused = await request('POST', path + '/headlines', { headlines: [{ headline: 'Deposit policies that customers accept' }] });
  assert.equal(reused.body.summary.inserted, 1);
  assert.equal((await request('POST', path + '/headlines/' + deposits.id + '/schedule')).status, 409);
  assert.equal((await request('GET', path + '/headlines/' + deposits.id)).body.state, 'declined');
  const missing = '00000000-0000-4000-8000-000000000000';
  assert.equal((await request('POST', path + '/headlines/' + missing + '/schedule')).status, 404);
});

test('suggestions come from keyword research, best first, and never return once planned or declined', { timeout: 60000 }, async t => {
  const { app, request, beta, project, path } = await start(t);
  assert.equal((await request('POST', path + '/suggestions', {})).status, 409);
  await request('PUT', path + '/settings', { avoid: ['medical advice'], excludedCompetitors: ['Acme Booking'] });
  const other = (await request('POST', '/projects', { name: 'Other', domain: 'other.example.com' })).body;
  const [keywords, gap] = await seedRuns(app, project.id, [
    { observations: [
      { kind: 'keyword', label: 'salon booking software', value: 900, details: { difficulty: 30, intent: 'commercial' } },
      { kind: 'keyword', label: 'how to  reduce no-shows', value: 400, details: { difficulty: 10 } },
      { kind: 'keyword', label: 'acme booking pricing', value: 5000, details: { difficulty: 5 } },
      { kind: 'keyword', label: 'medical advice for stylists', value: 3000, details: { difficulty: 5 } },
      { kind: 'keyword', label: 'salon booking software 2025', value: 100, details: { difficulty: 30 } },
      { kind: 'keyword-suggestion', label: 'salon gift cards', value: null },
      { kind: 'source', label: 'Seed', value: 1 }, { kind: 'keyword', label: {}, value: 10 },
    ] },
    { capability: 'keyword-gap', observations: [
      { kind: 'keyword-gap', label: 'best salon apps', value: 300, details: { difficulty: 20, competitor: 'rival.example', position: 3 } },
    ] },
    { status: 'failed', observations: [{ kind: 'keyword', label: 'failed run query', value: 90000 }] },
    { project: other.id, observations: [{ kind: 'keyword', label: 'other project query', value: 90000 }] },
  ]);
  assert.equal((await request('POST', path + '/suggestions', { limit: 51 })).status, 400);
  assert.equal((await request('POST', path + '/suggestions', {}, beta)).status, 404);

  const first = await request('POST', path + '/suggestions', { limit: 2 });
  assert.equal(first.status, 200);
  assert.deepEqual(first.body.inserted.map(item => [item.headline, item.state, item.origin, item.keyword]), [
    ['Salon booking software: what to compare before you choose', 'suggested', 'suggested', 'salon booking software'],
    ['How to reduce no-shows', 'suggested', 'suggested', 'how to reduce no-shows'],
  ]);
  assert.deepEqual(first.body.inserted[0].evidence, { runId: keywords.id, kind: 'keyword', keyword: 'salon booking software',
    volume: 900, difficulty: 30, intent: 'commercial', competitor: null, position: null, score: 22.5 });
  assert.deepEqual(first.body.summary, { inserted: 2, available: 6, refused: 2, runs: 2 });

  await request('POST', path + '/headlines/' + first.body.inserted[1].id + '/decline');
  await request('POST', path + '/headlines', { headlines: [{ headline: 'Gift card ideas', slug: 'salon-gift-cards-a-practical-guide' }] });
  const second = await request('POST', path + '/suggestions');
  assert.deepEqual(second.body.inserted.map(item => [item.headline, item.slug]), [
    ['Best salon apps, compared', 'best-salon-apps-compared'],
    ['Salon gift cards: a practical guide', 'salon-gift-cards-a-practical-guide-2'],
  ]);
  assert.deepEqual([second.body.inserted[0].evidence.runId, second.body.inserted[0].evidence.competitor,
    second.body.inserted[0].evidence.position], [gap.id, 'rival.example', 3]);
  assert.deepEqual(second.body.summary, { inserted: 2, available: 4, refused: 2, runs: 2 });
  const waiting = await request('GET', path + '/headlines?state=suggested');
  assert.deepEqual(waiting.body.map(item => [item.keyword, item.evidence.score]), [
    ['salon booking software', 22.5], ['best salon apps', 15], ['salon gift cards', 0.17],
  ]);

  await request('PUT', path + '/settings', { autopilot: true });
  await seedRuns(app, project.id, [{ observations: [{ kind: 'keyword', label: 'salon waitlist', value: 50, details: {} }] }]);
  const third = await request('POST', path + '/suggestions', {});
  assert.deepEqual(third.body.inserted.map(item => [item.headline, item.state]), [['Salon waitlist: a practical guide', 'scheduled']]);
  assert.notEqual(third.body.inserted[0].scheduledAt, null);
  const queue = await request('GET', path + '/queue');
  assert.ok(queue.body.items.some(item => item.headline === 'Salon waitlist: a practical guide'));
});
