import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';
import { eq } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { BuyerQuestionsService } from '../dist/buyer-questions.service.js';
import { ResearchDatabase } from '../dist/database.js';
import { mentionProspects, outreachSettings, runs } from '../dist/schema.js';

const roundup = '<html lang="en"><head><title>Best salon apps &amp; tools</title></head><body><h1>Salon apps</h1>'
  + '<p>We like <a href="https://rival.example/pricing">Rival</a> for small salons.</p></body></html>';
const french = '<html lang="fr-FR"><head><title>Les 10 meilleures applis</title></head><body><p>Rival</p></body></html>';
const linked = '<html lang="en"><body><p>Try <a href="https://slotwise.example.com/">Slotwise</a>.</p></body></html>';
const served = { '/salon-roundup': roundup, '/salon-roundup-2': roundup, '/top-10-booking': french, '/already': linked };
// What runs while a page is being read, before it is served.
const whileReading = new Map();

async function pages(t) {
  const server = createServer(async (request, response) => {
    const during = whileReading.get(request.url);
    whileReading.delete(request.url);
    if (during) await during();
    const body = served[request.url];
    if (body) {
      response.writeHead(200, { 'content-type': 'text/html' });
      response.end(body);
      return;
    }
    response.writeHead(404);
    response.end();
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  t.after(() => server.close());
  return 'http://127.0.0.1:' + server.address().port;
}

async function start(t) {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  process.env.PINLER_LISTING_FETCH_ORIGIN = await pages(t);
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(async () => {
    await app.close();
    delete process.env.PINLER_LISTING_FETCH_ORIGIN;
  });
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, payload, key = alpha) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + key, 'content-type': 'application/json' },
      body: payload === undefined ? undefined : JSON.stringify(payload) });
    const text = await response.text();
    return { status: response.status, body: text ? JSON.parse(text) : undefined };
  }
  const created = (await request('POST', '/projects', { name: 'Slotwise', domain: 'slotwise.example.com' })).body;
  const db = app.get(ResearchDatabase).db;
  return { app, request, db, projectId: created.id, project: '/projects/' + created.id, beta };
}

async function capture(request, project, input) {
  const job = await request('POST', project + '/runs', { providerId: 'answer-evidence', capability: 'answers', input });
  assert.equal(job.status, 202, JSON.stringify(job.body));
  for (let attempt = 0; attempt < 100; attempt += 1) {
    const run = (await request('GET', project + '/runs/' + job.body.id)).body;
    if (run.status === 'completed') return run;
    assert.notEqual(run.status, 'failed', JSON.stringify(run));
    await sleep(100);
  }
  assert.fail('The capture did not complete.');
}

async function stored(db, projectId, capability, input, observations) {
  const id = randomUUID();
  await db.insert(runs).values({ id, projectId, series: 'd'.repeat(64), providerId: 'stored-evidence', capability,
    status: 'completed', input, observations });
  return id;
}

// Cited pages of other sites, link gap referring sites and ranked lists, with the project's own site, a saved
// competitor and a blocked domain among them.
async function evidence(request, db, projectId, project) {
  await request('PUT', project + '/buyer-questions', { revision: 0, questions: [], competitors: ['rival.example'] });
  const base = { engine: 'Recorded engine', answer: 'A captured answer.', comparisonDomains: 'rival.example' };
  await capture(request, project, { ...base, prompt: 'Which salon booking app is best?', citations: [
    'https://blog.example.org/salon-roundup', 'https://rival.example/pricing', 'https://slotwise.example.com/features'] });
  await capture(request, project, { ...base, prompt: 'How do I cut salon no-shows?', citations: [
    'https://blog.example.org/salon-roundup', 'https://news.example.net/salons'] });
  const gapRun = await stored(db, projectId, 'link-gap', { targets: { 1: 'rival.example' } }, [
    { kind: 'link-gap', label: 'directory.example.com', value: 12, details: { competitor: 'rival.example' } },
    { kind: 'link-gap', label: 'www.rival.example', value: 3, details: { competitor: 'rival.example' } },
    { kind: 'link-gap', label: 'blocked.example', value: 1, details: { competitor: 'rival.example' } }]);
  const rankRun = await stored(db, projectId, 'rank', { keyword: 'salon booking app' }, [
    { kind: 'supplier', label: 'Source', value: 'Archived' },
    { kind: 'organic-result', label: 'The 10 best salon booking apps', value: 3,
      url: 'https://lists.example.net/top-10-booking/' },
    { kind: 'organic-result', label: 'How to cut no-shows', value: 4, url: 'https://howto.example.com/no-shows' },
    { kind: 'organic-result', label: 'Best booking apps', value: 1, url: 'https://slotwise.example.com/best' }]);
  return { gapRun, rankRun };
}

async function prospectAt(request, project, address) {
  const listed = await request('GET', project + '/prospects?limit=200');
  const found = listed.body.prospects.find(item => item.address === address);
  assert.ok(found, address + ' is not a prospect: ' + JSON.stringify(listed.body.prospects.map(item => item.address)));
  return found;
}

test('prospects come from cited pages, link gaps and ranked lists, without own, competing or blocked sites',
  { timeout: 60000 }, async t => {
    const { request, db, projectId, project, beta } = await start(t);
    const { gapRun, rankRun } = await evidence(request, db, projectId, project);
    const blocked = await request('POST', project + '/outreach/blocked-domains', { domains: ['https://Blocked.example/x'] });
    assert.deepEqual(blocked.body, { domains: ['blocked.example'], skipped: 0 });

    const refreshed = await request('POST', project + '/prospects/refresh');
    assert.equal(refreshed.status, 200, JSON.stringify(refreshed.body));
    assert.deepEqual(refreshed.body, { added: 4, updated: 0, leftOut: 0 });
    const listed = await request('GET', project + '/prospects');
    assert.deepEqual([listed.body.total, listed.body.counts], [4, { open: 4, shortlisted: 0, skipped: 0 }]);
    assert.deepEqual(listed.body.prospects.map(item => item.address).toSorted(), [
      'https://blog.example.org/salon-roundup', 'https://directory.example.com/',
      'https://lists.example.net/top-10-booking', 'https://news.example.net/salons']);

    const roundupProspect = await prospectAt(request, project, 'https://blog.example.org/salon-roundup');
    assert.equal(roundupProspect.reasons.length, 1);
    const [cited] = roundupProspect.reasons;
    assert.deepEqual([cited.kind, cited.detail, typeof cited.runId, typeof cited.observation],
      ['cited', 'Answers cite it for 2 buyer questions', 'string', 'number']);
    const site = await prospectAt(request, project, 'https://directory.example.com/');
    assert.equal(site.site, true);
    assert.deepEqual(site.reasons, [{ kind: 'link-gap', detail: 'Links to rival.example (12 links), not to you',
      runId: gapRun, observation: 0, subject: 'rival.example' }]);
    const ranked = await prospectAt(request, project, 'https://lists.example.net/top-10-booking');
    assert.equal(ranked.title, 'The 10 best salon booking apps');
    assert.deepEqual(ranked.reasons, [{ kind: 'ranking-list',
      detail: 'Ranks 3 for "salon booking app"', runId: rankRun, observation: 1, subject: 'salon booking app' }]);

    assert.deepEqual((await request('POST', project + '/prospects/refresh')).body, { added: 0, updated: 0, leftOut: 0 });
    const gaps = await request('GET', project + '/prospects?reason=link-gap');
    assert.deepEqual(gaps.body.prospects.map(item => item.address), ['https://directory.example.com/']);
    const onSite = await request('GET', project + '/prospects?host=www.blog.example.org');
    assert.deepEqual(onSite.body.prospects.map(item => item.address), ['https://blog.example.org/salon-roundup']);
    assert.equal((await request('GET', project + '/prospects?state=done')).status, 400);
    assert.equal((await request('GET', project + '/prospects?reason=guess')).status, 400);
    assert.equal((await request('GET', project + '/prospects?host=two words')).status, 400);
    const read = await request('GET', project + '/prospects/' + site.id);
    assert.deepEqual([read.status, read.body.address], [200, 'https://directory.example.com/']);
    assert.equal((await request('GET', project + '/prospects/' + randomUUID())).status, 404);
    assert.equal((await request('GET', project + '/prospects', undefined, beta)).status, 404);
    assert.equal((await request('GET', project + '/prospects/' + site.id, undefined, beta)).status, 404);
  });

test('a prospect is shortlisted from a fresh reading, once per site, and skipped with a reason', { timeout: 60000 },
  async t => {
    const { request, db, projectId, project } = await start(t);
    await evidence(request, db, projectId, project);
    await request('POST', project + '/prospects/refresh');
    const roundupProspect = await prospectAt(request, project, 'https://blog.example.org/salon-roundup');
    const unread = await request('PATCH', project + '/prospects/' + roundupProspect.id, { state: 'shortlisted' });
    assert.equal(unread.status, 409);
    assert.match(unread.body.message, /^Read the page first/);

    const checked = await request('POST', project + '/prospects/' + roundupProspect.id + '/check');
    assert.equal(checked.status, 200, JSON.stringify(checked.body));
    assert.deepEqual({ ...checked.body.reading, checkedAt: undefined }, { state: 'found', linksProduct: false,
      mentionsProduct: false, competitorsLinked: ['rival.example'], competitorsMentioned: [],
      language: 'en', checkedAt: undefined });
    assert.equal(checked.body.title, 'Best salon apps & tools');
    assert.deepEqual(checked.body.reasons.map(reason => [reason.kind, reason.detail]), [
      ['cited', 'Answers cite it for 2 buyer questions'], ['leaves-you-out', 'Names rival.example, not your product']]);
    const shortlisted = await request('PATCH', project + '/prospects/' + roundupProspect.id, { state: 'shortlisted' });
    assert.deepEqual([shortlisted.status, shortlisted.body.state], [200, 'shortlisted']);

    const imported = await request('POST', project + '/prospects/import', { addresses: [
      'blog.example.org/salon-roundup-2', 'https://example.com/already'], note: 'From a newsletter' });
    assert.deepEqual([imported.body.added, imported.body.updated, imported.body.refused], [2, 0, []]);
    const second = await prospectAt(request, project, 'https://blog.example.org/salon-roundup-2');
    assert.deepEqual(second.reasons, [{ kind: 'imported', detail: 'From a newsletter', runId: null,
      observation: null }]);
    const plain = await request('POST', project + '/prospects/import', { addresses: ['plain.example.net'] });
    const added = await prospectAt(request, project, 'https://plain.example.net/');
    assert.deepEqual([plain.body.added, added.reasons[0].detail], [1, 'Added by hand']);
    await request('POST', project + '/prospects/' + second.id + '/check');
    const twice = await request('PATCH', project + '/prospects/' + second.id, { state: 'shortlisted' });
    assert.equal(twice.status, 409);
    assert.match(twice.body.message, /^Another address of blog\.example\.org is already shortlisted/);

    const linkedProspect = await prospectAt(request, project, 'https://example.com/already');
    await request('POST', project + '/prospects/' + linkedProspect.id + '/check');
    const done = await request('PATCH', project + '/prospects/' + linkedProspect.id, { state: 'shortlisted' });
    assert.match(done.body.message, /already links to your product/);

    const news = await prospectAt(request, project, 'https://news.example.net/salons');
    const gone = await request('POST', project + '/prospects/' + news.id + '/check');
    assert.equal(gone.body.reading.state, 'gone');
    assert.match((await request('PATCH', project + '/prospects/' + news.id, { state: 'shortlisted' })).body.message, /gone/);
    const silent = await request('PATCH', project + '/prospects/' + news.id, { state: 'skipped' });
    assert.equal(silent.status, 400);
    const skipped = await request('PATCH', project + '/prospects/' + news.id, { state: 'skipped', skipReason: ' Page removed ' });
    assert.deepEqual([skipped.body.state, skipped.body.skipReason], ['skipped', 'Page removed']);
    const reopened = await request('PATCH', project + '/prospects/' + news.id, { state: 'open' });
    assert.deepEqual([reopened.body.state, reopened.body.skipReason], ['open', null]);
  });

test('targeting keeps languages, leaves reasons out and blocking skips a site', { timeout: 60000 }, async t => {
  const { request, db, projectId, project } = await start(t);
  await evidence(request, db, projectId, project);
  await request('POST', project + '/prospects/refresh');
  assert.deepEqual((await request('GET', project + '/outreach/targeting')).body,
    { revision: 0, skipReasons: [], languages: [], blockedDomains: [], updatedAt: null });
  const saved = await request('PUT', project + '/outreach/targeting', { revision: 0, skipReasons: [], languages: ['EN'] });
  assert.equal(saved.status, 200, JSON.stringify(saved.body));
  assert.deepEqual([saved.body.revision, saved.body.languages], [1, ['en']]);
  const stale = await request('PUT', project + '/outreach/targeting', { revision: 0, skipReasons: [], languages: [] });
  assert.equal(stale.status, 409);
  const badLanguage = await request('PUT', project + '/outreach/targeting', { revision: 1, skipReasons: [], languages: ['e1'] });
  assert.equal(badLanguage.status, 400);

  const ranked = await prospectAt(request, project, 'https://lists.example.net/top-10-booking');
  const checked = await request('POST', project + '/prospects/' + ranked.id + '/check');
  assert.equal(checked.body.reading.language, 'fr');
  const french = await request('PATCH', project + '/prospects/' + ranked.id, { state: 'shortlisted' });
  assert.deepEqual([french.status, french.body.message],
    [409, 'The page is in fr, a language your targeting leaves out.']);

  const narrowed = await request('PUT', project + '/outreach/targeting', { revision: 1, skipReasons: ['ranking-list'],
    languages: ['en'] });
  assert.equal(narrowed.body.revision, 2);
  assert.deepEqual((await request('POST', project + '/prospects/refresh')).body, { added: 0, updated: 0, leftOut: 1 });
  const left = await request('GET', project + '/prospects/' + ranked.id);
  assert.deepEqual([left.body.state, left.body.skipReason], ['skipped', 'Left out by your targeting.']);

  const imported = await request('POST', project + '/prospects/import', { addresses: ['example', 'slotwise.example.com/pricing',
    'rival.example', 'directory.example.com', 'https://blog.example.org/salon-roundup/?utm_source=list', 'fresh.example.org'] });
  assert.deepEqual([imported.body.added, imported.body.updated], [1, 2]);
  assert.deepEqual(imported.body.refused, [{ line: 'example', reason: 'Not a web address.' },
    { line: 'slotwise.example.com/pricing', reason: 'Your own site.' },
    { line: 'rival.example', reason: "A saved competitor's site." }]);

  const roundupProspect = await prospectAt(request, project, 'https://blog.example.org/salon-roundup');
  await request('POST', project + '/prospects/' + roundupProspect.id + '/check');
  await request('PATCH', project + '/prospects/' + roundupProspect.id, { state: 'shortlisted' });
  const blocked = await request('POST', project + '/outreach/blocked-domains', { domains: ['example.org'] });
  assert.deepEqual(blocked.body, { domains: ['example.org'], skipped: 2 });
  const onSite = await request('GET', project + '/prospects?state=skipped&limit=200');
  assert.deepEqual(onSite.body.prospects.filter(item => item.host.endsWith('example.org'))
    .map(item => [item.address, item.skipReason]).toSorted(), [
    ['https://blog.example.org/salon-roundup', 'Blocked: example.org.'],
    ['https://fresh.example.org/', 'Blocked: example.org.']]);
  const refused = await request('POST', project + '/prospects/import', { addresses: ['news.example.org/a'] });
  assert.deepEqual(refused.body.refused, [{ line: 'news.example.org/a', reason: 'You blocked example.org.' }]);
  const unblocked = await request('POST', project + '/outreach/blocked-domains/unblock', { domains: ['www.example.org'] });
  assert.deepEqual([unblocked.status, unblocked.body], [200, { domains: [] }]);
  assert.equal((await request('POST', project + '/outreach/blocked-domains/unblock', { domains: ['not a site'] })).status,
    400);
  assert.deepEqual((await request('GET', project + '/outreach/blocked-domains')).body, { domains: [] });
  assert.equal((await request('GET', project + '/prospects/' + roundupProspect.id)).body.state, 'skipped');
});

test('many recent rank runs do not hide an older link gap run', { timeout: 60000 }, async t => {
  const { request, db, projectId, project } = await start(t);
  await db.insert(runs).values({ id: randomUUID(), projectId, series: 'a'.repeat(64), providerId: 'stored-evidence',
    capability: 'link-gap', status: 'completed', input: {}, createdAt: new Date(Date.now() - 10 * 86_400_000),
    observations: [{ kind: 'link-gap', label: 'directory.example.com', value: 4, details: { competitor: 'rival.example' } }] });
  const rankRuns = Array.from({ length: 200 }, (_, index) => ({ id: randomUUID(), projectId, series: 'b'.repeat(64),
    providerId: 'stored-evidence', capability: 'rank', status: 'completed', input: { keyword: 'salon app ' + index },
    observations: [{ kind: 'organic-result', label: 'How to cut no-shows', value: 1, url: 'https://howto.example.com/' + index }] }));
  await db.insert(runs).values(rankRuns);
  assert.deepEqual((await request('POST', project + '/prospects/refresh')).body, { added: 1, updated: 0, leftOut: 0 });
  const gaps = await request('GET', project + '/prospects?reason=link-gap');
  assert.deepEqual(gaps.body.prospects.map(item => item.address), ['https://directory.example.com/']);
});

test('a page keeps one ranking reason per keyword and a site one link gap reason per competitor', { timeout: 60000 },
  async t => {
    const { request, db, projectId, project } = await start(t);
    async function recorded(capability, input, observation, daysAgo) {
      const id = randomUUID();
      await db.insert(runs).values({ id, projectId, series: 'e'.repeat(64), providerId: 'stored-evidence', capability,
        status: 'completed', input, observations: [observation], createdAt: new Date(Date.now() - daysAgo * 86_400_000) });
      return id;
    }
    const ranked = (keyword, position, daysAgo) => recorded('rank', { keyword }, { kind: 'organic-result',
      label: 'Best salon apps', value: position, url: 'https://lists.example.net/salon-apps' }, daysAgo);
    const gap = (competitor, links, daysAgo) => recorded('link-gap', {}, { kind: 'link-gap',
      label: 'directory.example.com', value: links, details: { competitor } }, daysAgo);
    const summary = prospect => prospect.reasons.map(reason => [reason.detail, reason.runId]);
    await ranked('salon app', 4, 3);
    await ranked('salon app', 3, 2);
    const newest = await ranked('salon app', 2, 1);
    const otherKeyword = await ranked('booking app', 6, 2);
    await gap('rival.example', 10, 3);
    const newestGap = await gap('rival.example', 12, 1);
    const otherCompetitor = await gap('bookfast.example', 2, 2);

    assert.deepEqual((await request('POST', project + '/prospects/refresh')).body, { added: 2, updated: 0, leftOut: 0 });
    const page = await prospectAt(request, project, 'https://lists.example.net/salon-apps');
    assert.deepEqual(summary(page), [['Ranks 2 for "salon app"', newest], ['Ranks 6 for "booking app"', otherKeyword]]);
    const site = await prospectAt(request, project, 'https://directory.example.com/');
    assert.deepEqual(summary(site), [['Links to rival.example (12 links), not to you', newestGap],
      ['Links to bookfast.example (2 links), not to you', otherCompetitor]]);

    const latest = await ranked('salon app', 1, 0);
    assert.deepEqual((await request('POST', project + '/prospects/refresh')).body, { added: 0, updated: 1, leftOut: 0 });
    const moved = await prospectAt(request, project, 'https://lists.example.net/salon-apps');
    assert.deepEqual(summary(moved), [['Ranks 1 for "salon app"', latest], ['Ranks 6 for "booking app"', otherKeyword]]);
  });

test('leaving out cited pages also skips one whose reading leaves you out', { timeout: 60000 }, async t => {
  const { request, db, projectId, project } = await start(t);
  await evidence(request, db, projectId, project);
  await request('POST', project + '/prospects/refresh');
  const roundupProspect = await prospectAt(request, project, 'https://blog.example.org/salon-roundup');
  const checked = await request('POST', project + '/prospects/' + roundupProspect.id + '/check');
  assert.deepEqual(checked.body.reasons.map(reason => reason.kind), ['cited', 'leaves-you-out']);
  await request('PUT', project + '/outreach/targeting', { revision: 0, skipReasons: ['cited'], languages: [] });
  assert.deepEqual((await request('POST', project + '/prospects/refresh')).body, { added: 0, updated: 0, leftOut: 2 });
  const left = await request('GET', project + '/prospects/' + roundupProspect.id);
  assert.deepEqual([left.body.state, left.body.skipReason], ['skipped', 'Left out by your targeting.']);
});

test('the targeting refuses to leave out "leaves you out" and ignores it in a targeting saved before', { timeout: 60000 },
  async t => {
    const { request, db, projectId, project } = await start(t);
    const refused = await request('PUT', project + '/outreach/targeting', { revision: 0, skipReasons: ['leaves-you-out'],
      languages: [] });
    assert.equal(refused.status, 400);
    await db.insert(outreachSettings).values({ projectId, skipReasons: ['leaves-you-out', 'ranking-list'], languages: [] });
    const read = await request('GET', project + '/outreach/targeting');
    assert.deepEqual(read.body.skipReasons, ['ranking-list']);
    const saved = await request('PUT', project + '/outreach/targeting', { revision: read.body.revision,
      skipReasons: read.body.skipReasons, languages: ['en'] });
    assert.deepEqual([saved.status, saved.body.skipReasons], [200, ['ranking-list']]);
  });

test('a newer reading of the cited page keeps the language the prospect reading found', { timeout: 60000 }, async t => {
  const { request, project } = await start(t);
  await request('PUT', project + '/buyer-questions', { revision: 0, questions: [], competitors: ['rival.example'] });
  await capture(request, project, { engine: 'Recorded engine', answer: 'A captured answer.',
    comparisonDomains: 'rival.example', prompt: 'Which salon booking app is best?',
    citations: ['https://guides.example.org/top-10-booking'] });
  await request('PUT', project + '/outreach/targeting', { revision: 0, skipReasons: [], languages: ['en'] });
  const cited = await request('GET', project + '/cited-pages?owner=other');
  const page = cited.body.pages.find(item => item.url === 'https://guides.example.org/top-10-booking');
  async function readCitedPage() {
    const checked = await request('POST', project + '/cited-pages/' + page.pageId + '/check');
    assert.equal(checked.status, 200, JSON.stringify(checked.body));
    await request('POST', project + '/prospects/refresh');
  }
  async function shortlist() {
    const prospect = await prospectAt(request, project, 'https://guides.example.org/top-10-booking');
    const refused = await request('PATCH', project + '/prospects/' + prospect.id, { state: 'shortlisted' });
    assert.equal(refused.status, 409);
    return { prospect, message: refused.body.message };
  }

  await readCitedPage();
  const unknown = await shortlist();
  assert.equal(unknown.prospect.reading.language, null);
  assert.match(unknown.message, /^Pinler does not know this page's language/);
  const own = await request('POST', project + '/prospects/' + unknown.prospect.id + '/check');
  assert.equal(own.body.reading.language, 'fr');
  await sleep(20);
  await readCitedPage();
  const french = await shortlist();
  assert.equal(french.prospect.reading.language, 'fr');
  assert.ok(french.prospect.reading.checkedAt > own.body.reading.checkedAt);
  assert.equal(french.message, 'The page is in fr, a language your targeting leaves out.');
});

test('a prospect on a blocked, own or competing site is neither shortlisted nor reopened', { timeout: 60000 }, async t => {
  const { request, project } = await start(t);
  const addresses = ['https://news.example.org/salon-roundup', 'https://bookfast.example/salon-roundup-2',
    'https://bookings.example.net/top-10-booking'];
  assert.equal((await request('POST', project + '/prospects/import', { addresses })).body.added, 3);
  const prospects = [];
  for (const address of addresses) {
    const prospect = await prospectAt(request, project, address);
    const checked = await request('POST', project + '/prospects/' + prospect.id + '/check');
    assert.equal(checked.body.reading.state, 'found');
    prospects.push(prospect);
  }
  const [onBlocked, onCompetitor, onOwn] = prospects;
  const move = (prospect, change) => request('PATCH', project + '/prospects/' + prospect.id, change);
  async function refused(prospect, change) {
    const answer = await move(prospect, change);
    return [answer.status, answer.body.message];
  }

  await request('POST', project + '/outreach/blocked-domains', { domains: ['example.org'] });
  assert.deepEqual(await refused(onBlocked, { state: 'open' }), [409, 'You blocked example.org. Unblock it first.']);
  await request('PUT', project + '/buyer-questions', { revision: 0, questions: [], competitors: ['bookfast.example'] });
  assert.deepEqual(await refused(onCompetitor, { state: 'shortlisted' }),
    [409, "A saved competitor's site. Skip it instead."]);
  await request('PUT', project + '/profile', { name: 'Slotwise', kind: 'saas', summary: 'Salon booking.',
    description: 'Online booking for salons.', pricing: 'paid', openSource: false,
    websiteUrl: 'https://bookings.example.net' });
  assert.deepEqual(await refused(onOwn, { state: 'shortlisted' }), [409, 'Your own site. Skip it instead.']);
  await move(onOwn, { state: 'skipped', skipReason: 'Our own site' });
  assert.deepEqual(await refused(onOwn, { state: 'open' }), [409, 'Your own site. Leave it skipped.']);

  await request('POST', project + '/outreach/blocked-domains/unblock', { domains: ['example.org'] });
  assert.equal((await move(onBlocked, { state: 'open' })).body.state, 'open');
  assert.equal((await move(onBlocked, { state: 'shortlisted' })).body.state, 'shortlisted');
});

// Runs `action` once, just before the first write to `table` or the first transaction, whichever comes first.
function beforeFirstWrite(db, table, action) {
  let pending = action;
  const update = db.update;
  const transaction = db.transaction;
  async function runPending() {
    const run = pending;
    pending = null;
    if (run) await run();
  }
  function afterPending(query) {
    return { then: (resolve, reject) => runPending().then(query).then(resolve, reject) };
  }
  db.update = target => {
    if (!pending || target !== table) return update.call(db, target);
    return { set: values => ({ where: condition => {
      const query = () => update.call(db, target).set(values).where(condition);
      return { ...afterPending(query), returning: fields => afterPending(() => query().returning(fields)) };
    } }) };
  };
  db.transaction = async (...input) => {
    await runPending();
    return transaction.apply(db, input);
  };
  return () => {
    delete db.update;
    delete db.transaction;
  };
}

test('a refresh keeps the reading a check wrote while it was merging', { timeout: 60000 }, async t => {
  const { request, db, project } = await start(t);
  await request('PUT', project + '/buyer-questions', { revision: 0, questions: [], competitors: ['rival.example'] });
  const base = { engine: 'Recorded engine', answer: 'A captured answer.', comparisonDomains: 'rival.example' };
  await capture(request, project, { ...base, prompt: 'Which salon booking app is best?',
    citations: ['https://blog.example.org/salon-roundup'] });
  await request('POST', project + '/prospects/refresh');
  const prospect = await prospectAt(request, project, 'https://blog.example.org/salon-roundup');
  await capture(request, project, { ...base, prompt: 'How do I cut salon no-shows?',
    citations: ['https://blog.example.org/salon-roundup'] });
  let checked;
  const restore = beforeFirstWrite(db, mentionProspects, async () => {
    checked = await request('POST', project + '/prospects/' + prospect.id + '/check');
  });
  const refreshed = await request('POST', project + '/prospects/refresh');
  restore();
  assert.equal(checked.status, 200, JSON.stringify(checked.body));
  assert.deepEqual(refreshed.body, { added: 0, updated: 1, leftOut: 0 });
  const after = await request('GET', project + '/prospects/' + prospect.id);
  assert.deepEqual(after.body.reading, checked.body.reading);
  assert.deepEqual(after.body.reasons.map(reason => reason.detail), ['Answers cite it for 2 buyer questions',
    'Names rival.example, not your product']);
});

test('a check keeps a reason added while it read the page', { timeout: 60000 }, async t => {
  const { request, project } = await start(t);
  const address = 'https://blog.example.org/salon-roundup';
  await request('POST', project + '/prospects/import', { addresses: [address], note: 'From a newsletter' });
  const prospect = await prospectAt(request, project, address);
  let again;
  whileReading.set('/salon-roundup', async () => {
    again = await request('POST', project + '/prospects/import', { addresses: [address], note: 'From a podcast' });
  });
  const checked = await request('POST', project + '/prospects/' + prospect.id + '/check');
  assert.deepEqual([again.body.updated, checked.body.reading.state], [1, 'found']);
  assert.deepEqual(checked.body.reasons.map(reason => reason.detail), ['From a newsletter', 'From a podcast']);
  assert.equal(checked.body.title, 'Best salon apps & tools');
});

test('a page cited or imported as http is one prospect at its https address, read like any other', { timeout: 60000 },
  async t => {
    const { request, project } = await start(t);
    await capture(request, project, { engine: 'Recorded engine', answer: 'A captured answer.',
      prompt: 'Which salon booking app is best?', citations: ['http://blog.example.org/salon-roundup'] });
    const cited = await request('GET', project + '/cited-pages?owner=other');
    const page = cited.body.pages.find(item => item.url === 'http://blog.example.org/salon-roundup');
    const unread = await request('POST', project + '/cited-pages/' + page.pageId + '/check');
    assert.equal(unread.body.check.state, 'unreadable');
    assert.deepEqual((await request('POST', project + '/prospects/refresh')).body, { added: 1, updated: 0, leftOut: 0 });
    const prospect = await prospectAt(request, project, 'https://blog.example.org/salon-roundup');
    assert.equal(prospect.reading, null);
    const checked = await request('POST', project + '/prospects/' + prospect.id + '/check');
    assert.equal(checked.body.reading.state, 'found');
    const imported = await request('POST', project + '/prospects/import', { addresses: ['http://blog.example.org/salon-roundup'] });
    assert.deepEqual([imported.body.added, imported.body.updated], [0, 1]);
  });

test('leaving out prospects by targeting spares one shortlisted meanwhile', { timeout: 60000 }, async t => {
  const { request, db, projectId, project } = await start(t);
  await evidence(request, db, projectId, project);
  await request('POST', project + '/prospects/refresh');
  const ranked = await prospectAt(request, project, 'https://lists.example.net/top-10-booking');
  await request('PUT', project + '/outreach/targeting', { revision: 0, skipReasons: ['ranking-list'], languages: [] });
  const restore = beforeFirstWrite(db, mentionProspects, async () => {
    await db.update(mentionProspects).set({ state: 'shortlisted' }).where(eq(mentionProspects.id, ranked.id));
  });
  const refreshed = await request('POST', project + '/prospects/refresh');
  restore();
  assert.deepEqual(refreshed.body, { added: 0, updated: 0, leftOut: 0 });
  assert.equal((await request('GET', project + '/prospects/' + ranked.id)).body.state, 'shortlisted');
});

test('a refresh leaves out a site blocked while it gathered prospects', { timeout: 60000 }, async t => {
  const { app, request, db, projectId, project } = await start(t);
  await evidence(request, db, projectId, project);
  const questions = app.get(BuyerQuestionsService);
  const gather = questions.otherSitePages;
  questions.otherSitePages = async (...input) => {
    delete questions.otherSitePages;
    await request('POST', project + '/outreach/blocked-domains', { domains: ['example.net'] });
    return gather.apply(questions, input);
  };
  assert.deepEqual((await request('POST', project + '/prospects/refresh')).body, { added: 3, updated: 0, leftOut: 0 });
  const listed = await request('GET', project + '/prospects?limit=200');
  assert.deepEqual(listed.body.prospects.map(item => item.address).toSorted(), ['https://blocked.example/',
    'https://blog.example.org/salon-roundup', 'https://directory.example.com/']);
});

test('an unblock keeps a site blocked while it was saved', { timeout: 60000 }, async t => {
  const { request, db, project } = await start(t);
  await request('POST', project + '/outreach/blocked-domains', { domains: ['old.example.net'] });
  const restore = beforeFirstWrite(db, outreachSettings, async () => {
    await request('POST', project + '/outreach/blocked-domains', { domains: ['new.example.net'] });
  });
  const unblocked = await request('POST', project + '/outreach/blocked-domains/unblock', { domains: ['old.example.net'] });
  restore();
  assert.deepEqual(unblocked.body, { domains: ['new.example.net'] });
  assert.deepEqual((await request('GET', project + '/outreach/blocked-domains')).body, { domains: ['new.example.net'] });
});
