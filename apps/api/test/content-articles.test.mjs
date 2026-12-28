import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { test } from 'node:test';
import { createApp } from '../dist/app.js';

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
  const path = '/projects/' + project.id + '/content';
  await request('PUT', path + '/settings', { audience: 'Salon owners', avoid: ['medical advice'],
    excludedCompetitors: ['Acme Booking'] });
  const added = await request('POST', path + '/headlines', { headlines: [
    { headline: 'How to cut no-shows at a salon', keyword: 'salon no-shows' },
    { headline: 'Gift cards for salons' },
  ] });
  const [first, second] = added.body.inserted;
  return { request, beta, path, first, second };
}

const filler = (count) => Array.from({ length: count }, (_, index) => 'word' + index).join(' ');
const body = 'Salon no-shows cost a chair a full slot.\n\n## Reminders\n\n' + filler(320);
const meta = 'Why salon clients miss appointments, and the reminder and deposit habits that bring the empty slots back.';

test('a brief gives the rules the draft is checked against', { timeout: 60000 }, async t => {
  const { request, beta, path, first } = await start(t);
  const brief = await request('GET', path + '/headlines/' + first.id + '/brief');
  assert.equal(brief.status, 200);
  assert.equal(brief.body.headline.id, first.id);
  assert.equal(brief.body.language, 'en');
  assert.deepEqual(brief.body.excludedCompetitors, ['Acme Booking']);
  assert.deepEqual(brief.body.rules.metaDescription, { min: 70, max: 160 });
  assert.ok(brief.body.instructions.includes('Write in en for Salon owners.'));
  assert.ok(brief.body.instructions.includes('Never name Acme Booking.'));
  assert.ok(brief.body.instructions.includes('Use the query "salon no-shows" in the title or the opening.'));
  assert.equal(brief.body.article, null);
  assert.equal((await request('GET', path + '/headlines/' + first.id + '/brief', undefined, beta)).status, 404);
});

test('a submitted draft is stored, checked and marks the headline written', { timeout: 60000 }, async t => {
  const { request, beta, path, first, second } = await start(t);
  const submit = (headline, values, token) =>
    request('POST', path + '/headlines/' + headline.id + '/article', values, token);
  assert.equal((await submit(first, { metaDescription: meta, markdown: body }, beta)).status, 404);
  assert.equal((await submit(first, { metaDescription: meta })).status, 400);
  assert.equal((await submit(first, { metaDescription: meta, markdown: body, sources: ['ftp://example.com'] })).status, 400);
  assert.equal((await submit(first, { metaDescription: meta, markdown: body, origin: 'pinler' })).status, 400);
  const created = await submit(first, { metaDescription: meta, markdown: body, origin: 'agent' });
  assert.equal(created.status, 201);
  assert.deepEqual([created.body.title, created.body.slug, created.body.state, created.body.revision, created.body.origin],
    ['How to cut no-shows at a salon', 'how-to-cut-no-shows-at-a-salon', 'draft', 1, 'agent']);
  assert.deepEqual(created.body.checks, []);
  assert.equal(created.body.headline.state, 'written');
  assert.match(created.body.contentHash, /^[a-f0-9]{64}$/);
  assert.equal(created.body.jsonLd['@type'], 'BlogPosting');
  assert.equal(created.body.jsonLd.keywords, 'salon no-shows');
  const again = await submit(first, { metaDescription: meta, markdown: body });
  assert.equal(again.status, 409);
  const taken = await submit(second, { metaDescription: meta, markdown: body, slug: 'how-to-cut-no-shows-at-a-salon' });
  assert.equal(taken.status, 409);
  assert.match(taken.body.message, /slug/);
  assert.equal((await request('GET', path + '/headlines/' + second.id)).body.state, 'scheduled');
  const named = await submit(second, { metaDescription: '', markdown: 'Unlike Acme Booking, gift cards sell. 30% more.' });
  assert.equal(named.status, 201);
  assert.deepEqual(named.body.checks.filter(check => check.severity === 'blocking').map(check => check.code),
    ['excluded-competitor', 'missing-meta-description']);
  const list = await request('GET', path + '/articles');
  assert.deepEqual(list.body.map(item => [item.title, item.blocking]), [['Gift cards for salons', 2],
    ['How to cut no-shows at a salon', 0]]);
  assert.equal(list.body[0].markdown, undefined);
  assert.equal((await request('GET', path + '/articles?state=published')).status, 400);
  const brief = await request('GET', path + '/headlines/' + first.id + '/brief');
  assert.equal(brief.body.article.id, created.body.id);
});

test('an edit is a new version that needs a new approval', { timeout: 60000 }, async t => {
  const { request, beta, path, first } = await start(t);
  const created = (await request('POST', path + '/headlines/' + first.id + '/article',
    { metaDescription: meta, markdown: body })).body;
  const article = path + '/articles/' + created.id;
  assert.equal((await request('GET', article, undefined, beta)).status, 404);
  assert.equal((await request('POST', article + '/approve', { contentHash: 'f'.repeat(64) })).status, 409);
  const approved = await request('POST', article + '/approve', { contentHash: created.contentHash });
  assert.equal(approved.status, 200);
  assert.deepEqual([approved.body.state, approved.body.approvedHash], ['approved', created.contentHash]);
  const repeat = await request('POST', article + '/approve', { contentHash: created.contentHash });
  assert.equal(repeat.status, 200);
  const unchanged = await request('PATCH', article, { revision: 1, markdown: body });
  assert.deepEqual([unchanged.body.revision, unchanged.body.state], [1, 'approved']);
  const edited = await request('PATCH', article, { revision: 1, markdown: body + '\n\nOne more line.' });
  assert.equal(edited.status, 200);
  assert.deepEqual([edited.body.revision, edited.body.state, edited.body.approvedHash], [2, 'draft', null]);
  assert.notEqual(edited.body.contentHash, created.contentHash);
  const stale = await request('PATCH', article, { revision: 1, title: 'Another title' });
  assert.equal(stale.status, 409);
  const versions = await request('GET', article + '/versions');
  assert.deepEqual(versions.body.map(version => version.revision), [2, 1]);
  assert.equal(versions.body[0].markdown, undefined);
  const firstVersion = await request('GET', article + '/versions/1');
  assert.equal(firstVersion.body.markdown, body);
  assert.equal((await request('GET', article + '/versions/9')).status, 404);
  assert.equal((await request('POST', article + '/approve', { contentHash: created.contentHash })).status, 409);
});

test('approval runs the checks again against current settings', { timeout: 60000 }, async t => {
  const { request, path, first } = await start(t);
  const created = (await request('POST', path + '/headlines/' + first.id + '/article',
    { metaDescription: meta, markdown: body + '\n\nReminders beat Initech forms.' })).body;
  assert.deepEqual(created.checks, []);
  await request('PUT', path + '/settings', { excludedCompetitors: ['Acme Booking', 'Initech'] });
  const refused = await request('POST', path + '/articles/' + created.id + '/approve', { contentHash: created.contentHash });
  assert.equal(refused.status, 409);
  assert.match(refused.body.message, /"Initech"/);
  const stored = await request('GET', path + '/articles/' + created.id);
  assert.deepEqual([stored.body.state, stored.body.checks[0].code], ['draft', 'excluded-competitor']);
});
