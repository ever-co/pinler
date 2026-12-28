import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { test } from 'node:test';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import {
  contentArticleClicks, contentCmsConnections, contentCmsSyncs, contentDeliveries, contentIndexChecks, contentIndexPings,
  contentRepositorySyncs, contentSites, contentWebhooks,
} from '../dist/schema.js';

const filler = count => Array.from({ length: count }, (_, index) => 'word' + index).join(' ');
const body = 'Salon no-shows cost a chair a full slot.\n\n## Reminders\n\n' + filler(320);
const meta = 'Why salon clients miss appointments, and the reminder and deposit habits that bring the empty slots back.';
const sealed = ['sealed-webhook-secret', 'sealed-cms-credentials', 'indexnow-key-0123456789', 'token=hook-secret',
  'hook-path-secret'];
const at = minute => new Date(Date.UTC(2026, 11, 8, 9, minute));

async function start(t) {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, payload, token = alpha) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json' },
      body: payload === undefined ? undefined : JSON.stringify(payload) });
    const text = await response.text();
    return { status: response.status, text, body: text ? JSON.parse(text) : undefined };
  }
  return { request, beta, db: app.get(ResearchDatabase).db };
}

async function seedSentHistory(db, projectId, articleId) {
  await db.insert(contentSites).values({ projectId, articleAddress: 'https://slotwise.example.com/blog/{slug}',
    indexNow: true, indexNowKey: 'indexnow-key-0123456789' });
  const [webhook] = await db.insert(contentWebhooks).values({ projectId,
    url: 'https://hooks.example.com/hook-path-secret?token=hook-secret', secret: 'sealed-webhook-secret' }).returning();
  const [cms] = await db.insert(contentCmsConnections).values({ projectId, kind: 'wordpress',
    siteUrl: 'https://blog.slotwise.example.com', login: 'editor', credentials: 'sealed-cms-credentials' }).returning();
  await db.insert(contentDeliveries).values({ webhookId: webhook.id, articleId, event: 'article.published', revision: 2,
    state: 'delivered', attempts: 1, responseStatus: 200, deliveredAt: at(4), createdAt: at(3) });
  await db.insert(contentCmsSyncs).values({ connectionId: cms.id, articleId, event: 'article.published', revision: 2,
    state: 'sent', attempts: 1, remoteId: '41', remoteUrl: 'https://blog.slotwise.example.com/salon-no-shows/',
    sentAt: at(2), createdAt: at(1) });
  await db.insert(contentRepositorySyncs).values({ projectId, articleId, event: 'article.published', revision: 2,
    repository: 'slotwise/site', path: 'content/blog/salon-no-shows.md', state: 'opened', attempts: 1,
    pullRequestNumber: 7, pullRequestUrl: 'https://github.com/slotwise/site/pull/7', sentAt: at(3), createdAt: at(2) });
  await db.insert(contentIndexPings).values({ projectId, articleId, event: 'article.published',
    url: 'https://slotwise.example.com/blog/salon-no-shows', state: 'sent', attempts: 1, responseStatus: 200,
    sentAt: at(6), createdAt: at(5) });
  await db.insert(contentIndexChecks).values({ projectId, articleId, url: 'https://slotwise.example.com/blog/salon-no-shows',
    state: 'indexed', checks: 1, verdict: 'PASS', coverage: 'Submitted and indexed', checkedAt: at(30), createdAt: at(5) });
  await db.insert(contentArticleClicks).values({ articleId, url: 'https://slotwise.example.com/blog/salon-no-shows',
    clicks: 42, impressions: 900, previousClicks: 30, previousImpressions: 700, readAt: at(40) });
}

test('a project exports its settings, headlines, every article version and everything sent, without a secret', { timeout: 60000 }, async t => {
  const { request, beta, db } = await start(t);
  const project = (await request('POST', '/projects', { name: 'Slotwise', domain: 'slotwise.example.com' })).body;
  const content = '/projects/' + project.id + '/content';
  await request('PUT', content + '/settings', { audience: 'salon owners', cover: ['bookings'] });
  const added = await request('POST', content + '/headlines', { headlines: [
    { headline: 'How to cut no-shows at a salon', keyword: 'salon no-shows' },
    { headline: 'Deposits that clients accept' },
  ] });
  const [kept, declined] = added.body.inserted;
  await request('POST', content + '/headlines/' + declined.id + '/decline', {});
  const created = (await request('POST', content + '/headlines/' + kept.id + '/article',
    { metaDescription: meta, markdown: body })).body;
  const edited = await request('PATCH', content + '/articles/' + created.id,
    { revision: 1, markdown: body + '\n\nA second version.' });
  assert.equal(edited.status, 200);
  await seedSentHistory(db, project.id, created.id);

  assert.equal((await request('GET', content + '/export', undefined, beta)).status, 404);
  const exported = await request('GET', content + '/export');
  assert.equal(exported.status, 200);
  const document = exported.body;
  assert.equal(document.format, 'pinler-content-export');
  assert.equal(document.version, 1);
  assert.deepEqual(document.project, { id: project.id, name: 'Slotwise', domain: 'slotwise.example.com',
    market: project.market, language: project.language });
  assert.equal(document.settings.audience, 'salon owners');
  assert.deepEqual(document.headlines.map(headline => [headline.headline, headline.state]),
    [['How to cut no-shows at a salon', 'written'], ['Deposits that clients accept', 'declined']]);
  assert.equal(document.headlines[0].keyword, 'salon no-shows');

  const [article] = document.articles;
  assert.equal(document.articles.length, 1);
  assert.equal(article.revision, 2);
  assert.ok(article.markdown.endsWith('A second version.'));
  assert.deepEqual(article.versions.map(version => version.revision), [1, 2]);
  assert.equal(article.versions[0].markdown, body);
  assert.equal(article.versions[0].articleId, undefined);

  assert.deepEqual(document.publishing.map(entry => [entry.channel, entry.target, entry.address, entry.sentAt]), [
    ['wordpress', 'https://blog.slotwise.example.com', 'https://blog.slotwise.example.com/salon-no-shows/', at(2).toISOString()],
    ['github', 'slotwise/site', 'https://github.com/slotwise/site/pull/7', at(3).toISOString()],
    ['webhook', 'https://hooks.example.com', null, at(4).toISOString()],
    ['indexnow', 'IndexNow', 'https://slotwise.example.com/blog/salon-no-shows', at(6).toISOString()],
  ]);
  assert.deepEqual(document.publishing.map(entry => entry.revision), [2, 2, 2, null]);
  assert.deepEqual([document.indexing[0].articleTitle, document.indexing[0].verdict], [article.title, 'PASS']);
  assert.equal(document.indexing[0].lease, undefined);
  assert.deepEqual([document.searchPerformance[0].articleId, document.searchPerformance[0].clicks], [created.id, 42]);
  for (const secret of sealed) assert.ok(!exported.text.includes(secret), secret + ' must stay out of the export');

  const again = (await request('GET', content + '/export')).body;
  assert.deepEqual({ ...again, exportedAt: null }, { ...document, exportedAt: null });
});

test('a project without content exports empty lists and the default settings', { timeout: 60000 }, async t => {
  const { request } = await start(t);
  const project = (await request('POST', '/projects', { name: 'Quiet', domain: 'quiet.example.com' })).body;
  const document = (await request('GET', '/projects/' + project.id + '/content/export')).body;
  assert.deepEqual([document.headlines, document.articles, document.publishing, document.indexing,
    document.searchPerformance], [[], [], [], [], []]);
  assert.equal(document.settings.revision, 0);
});
