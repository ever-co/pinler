import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { eq, sql } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { runs, submissionEvents, submissions } from '../dist/schema.js';
import { SubmissionTracker } from '../dist/submission-tracker.js';
import { AlertWorker } from '../dist/alert-worker.js';

const listingUrl = 'https://directory.example.com/tools/pg-bridge';

const directory = {
  schemaVersion: 1, revision: 1, id: 'directory:listing-example', kind: 'directory', name: 'Listing Example',
  url: 'https://directory.example.com', description: 'A directory of MCP servers with a submission form.',
  topics: ['mcp'], accepts: ['mcp-server'], method: 'web-form', automation: 'prepared',
  form: { url: 'https://directory.example.com/submit' }, eligibility: [], requires: [],
  policy: { generatedText: 'allowed', rulesUrl: 'https://directory.example.com/submit', checklist: ['Fill in the form.'] },
  cost: 'free', verifiedAt: '2026-12-07', staleAfterDays: 60,
};

// The directory's site as a read-only stand-in. `page` is what the listing address answers right now.
function site() {
  const calls = [];
  let page = [404, '', {}];
  const server = createServer((request, response) => {
    calls.push(request.method + ' ' + request.url);
    if (request.method !== 'GET' || request.url !== '/tools/pg-bridge') {
      response.writeHead(404);
      return response.end();
    }
    response.writeHead(page[0], { 'content-type': 'text/html', ...page[2] });
    response.end(page[1]);
  });
  return { server, calls, show: (status, body, headers = {}) => { page = [status, body, headers]; } };
}

test('a directory listing page is recorded after the confirmation and followed until it goes away', { timeout: 120000 }, async t => {
  const key = randomBytes(32).toString('base64url');
  const folder = mkdtempSync(join(tmpdir(), 'pinler-listing-'));
  const playbook = join(folder, 'listing-example.json');
  writeFileSync(playbook, JSON.stringify(directory));
  const fixture = site();
  await new Promise(resolve => fixture.server.listen(0, '127.0.0.1', resolve));
  t.after(() => {
    fixture.server.close();
    rmSync(folder, { recursive: true, force: true });
  });
  process.env.PINLER_LISTING_FETCH_ORIGIN = 'http://127.0.0.1:' + fixture.server.address().port;
  process.env.PINLER_DESTINATION_FILES = playbook;
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha: key });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(async () => {
    await app.close();
    delete process.env.PINLER_LISTING_FETCH_ORIGIN;
    delete process.env.PINLER_DESTINATION_FILES;
  });
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, body) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + key, 'content-type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body) });
    return { status: response.status, body: await response.json() };
  }

  const project = (await request('POST', '/projects', { name: 'Pg Bridge', domain: 'pg-bridge.example.com' })).body;
  const path = '/projects/' + project.id;
  await request('PUT', path + '/profile', { name: 'Pg Bridge', kind: 'mcp-server', summary: 'Query PostgreSQL databases from any MCP client.',
    description: 'A server that exposes read-only PostgreSQL queries.', repositoryUrl: 'https://github.com/example-org/pg-bridge',
    websiteUrl: 'https://pg-bridge.example.com', license: 'MIT', pricing: 'open-source', openSource: true, categories: ['databases'] });
  const draft = (await request('POST', path + '/submissions', { destinationId: directory.id })).body;
  const entry = path + '/submissions/' + draft.id;
  assert.equal((await request('POST', entry + '/approve', { contentHash: draft.contentHash })).body.state, 'approved');

  const confirmation = 'https://forms.example.org/thanks/pg-bridge';
  const sent = (await request('POST', entry + '/result', { url: confirmation, route: 'agent' })).body;
  assert.deepEqual([sent.state, sent.receipt], ['sent', { kind: 'form', url: confirmation }]);
  assert.equal((await request('POST', entry + '/check', {})).status, 409, 'a confirmation page is not followed');

  const rule = await request('POST', path + '/alert-rules', { trigger: 'listing-removed', sinkId: 'inbox' });
  assert.deepEqual([rule.status, rule.body.trigger], [200, 'listing-removed']);
  const recorded = (await request('POST', entry + '/result', { url: listingUrl, route: 'agent' })).body;
  assert.deepEqual([recorded.state, recorded.receipt], ['sent', { kind: 'listing', url: listingUrl }]);
  const events = (await request('GET', entry)).body.events;
  assert.deepEqual(events.slice(0, 2).map(event => event.kind), ['recorded', 'sent']);
  assert.equal((await request('POST', entry + '/result', { url: listingUrl, route: 'agent' })).status, 200);
  const otherPage = 'https://directory.example.com/tools/other';
  const elsewhere = (await request('POST', entry + '/result', { url: otherPage, route: 'agent' })).body;
  assert.deepEqual([elsewhere.state, elsewhere.receipt], ['sent', { kind: 'listing', url: otherPage }],
    'a listing page recorded by mistake is replaced while the entry waits');
  const back = (await request('POST', entry + '/result', { url: listingUrl, route: 'agent' })).body;
  assert.deepEqual(back.receipt, { kind: 'listing', url: listingUrl });

  const early = (await request('POST', entry + '/check', {})).body;
  assert.deepEqual([early.state, early.error], ['sent', 'The listing page does not exist yet.']);
  fixture.show(500, '');
  const unreadable = (await request('POST', entry + '/check', {})).body;
  assert.deepEqual([unreadable.state, unreadable.error], ['sent', 'Pinler could not read the listing page. It tries again later.']);
  fixture.show(200, '<h1>Coming soon</h1>');
  const pending = (await request('POST', entry + '/check', {})).body;
  assert.deepEqual([pending.state, pending.error], ['sent', 'The listing page does not mention Pg Bridge.']);
  fixture.show(200, '<h1>A PostgreSQL bridge</h1><a href="https://pg-bridge.example.com">Website</a>');
  const listed = (await request('POST', entry + '/check', {})).body;
  assert.deepEqual([listed.state, listed.error], ['listed', null]);
  const shownEvent = (await request('GET', entry)).body.events[0];
  const website = { href: 'https://pg-bridge.example.com', rel: [] };
  assert.deepEqual(shownEvent.detail, { from: 'sent', reason: 'shown', url: listingUrl, link: website, indexable: true });
  await app.get(AlertWorker).wake();
  assert.deepEqual((await request('GET', path + '/alerts')).body, [], 'a listing that shows raises nothing');
  const before = (await request('GET', entry)).body.events.length;
  assert.equal((await request('POST', entry + '/check', {})).body.state, 'listed');
  assert.equal((await request('GET', entry)).body.events.length, before, 'the same link is recorded once');
  fixture.show(200, '<h1>A PostgreSQL bridge</h1><a rel="nofollow" href="https://pg-bridge.example.com">Website</a>');
  assert.equal((await request('POST', entry + '/check', {})).body.state, 'listed');
  const linked = (await request('GET', entry)).body.events[0];
  assert.deepEqual([linked.kind, linked.state, linked.detail], ['linked', 'listed',
    { url: listingUrl, link: { href: 'https://pg-bridge.example.com', rel: ['nofollow'] }, indexable: true }]);
  const reportLine = async () => (await request('GET', path + '/submissions/report')).body.find(line => line.submissionId === listed.id);
  const marked = await reportLine();
  assert.deepEqual([marked.link, marked.indexable], [{ found: true, href: 'https://pg-bridge.example.com', rel: ['nofollow'],
    followed: false }, true],
    'the results report carries the link the listing gives');
  const database = app.get(ResearchDatabase).db;
  await database.update(submissionEvents).set({ detail: sql`${submissionEvents.detail} - 'link'` })
    .where(eq(submissionEvents.submissionId, listed.id));
  fixture.show(200, '<h1>A PostgreSQL bridge</h1><p>pg-bridge.example.com</p>');
  assert.equal((await request('POST', entry + '/check', {})).body.state, 'listed');
  const unlinked = (await request('GET', entry)).body.events[0];
  assert.deepEqual([unlinked.kind, unlinked.detail], ['linked', { url: listingUrl, link: null, indexable: true }],
    'an entry listed before links were recorded gets its first reading');
  fixture.show(200, '<h1>A PostgreSQL bridge</h1><p>pg-bridge.example.com</p>', { 'x-robots-tag': 'noindex' });
  assert.equal((await request('POST', entry + '/check', {})).body.state, 'listed');
  const hidden = (await request('GET', entry)).body.events;
  assert.deepEqual([hidden[0].kind, hidden[0].detail], ['linked', { url: listingUrl, link: null, indexable: false }],
    'a page that stops letting search engines index it is recorded');
  const unindexed = await reportLine();
  assert.deepEqual([unindexed.link, unindexed.indexable], [{ found: false, href: null, rel: [], followed: false }, false]);
  await database.update(submissionEvents).set({ detail: sql`${submissionEvents.detail} - 'indexable'` })
    .where(eq(submissionEvents.submissionId, listed.id));
  assert.equal((await request('POST', entry + '/check', {})).body.state, 'listed');
  assert.equal((await request('GET', entry)).body.events.length, hidden.length + 1,
    'an entry checked before the index permission was recorded gets its first reading');
  const moved = await request('POST', entry + '/result', { url: otherPage, route: 'agent' });
  assert.equal(moved.status, 409, 'once the page shows the product, it stays the one followed');

  fixture.show(410, '');
  await app.get(ResearchDatabase).db.update(submissions).set({ lastCheckedAt: null }).where(eq(submissions.id, listed.id));
  await app.get(SubmissionTracker).wake();
  const removed = (await request('GET', entry)).body;
  assert.equal(removed.state, 'removed');
  assert.deepEqual(removed.events[0].detail, { from: 'listed', reason: 'missing', url: listingUrl });
  await app.get(AlertWorker).wake();
  const alerts = (await request('GET', path + '/alerts')).body;
  assert.deepEqual(alerts.map(alert => [alert.trigger, alert.providerId, alert.capability, alert.delivery]),
    [['listing-removed', 'pinler', 'listing-check', 'delivered']]);
  const [run] = await app.get(ResearchDatabase).db.select().from(runs).where(eq(runs.id, alerts[0].runId));
  assert.deepEqual([run.status, run.input], ['completed',
    { submissionId: listed.id, destinationId: directory.id, url: listingUrl }]);
  const history = await request('GET', path + '/runs?series=' + run.series);
  assert.deepEqual([history.status, history.body.map(item => item.id)], [200, [run.id]],
    'run history opens the series of a listing check');
  assert.deepEqual(run.observations.map(item => [item.kind, item.value, item.url]), [['listing', 'removed', listingUrl]]);
  assert.equal((await request('POST', entry + '/check', {})).status, 409);
  assert.ok(fixture.calls.every(call => call === 'GET /tools/pg-bridge'), 'Pinler only reads the listing page');
});
