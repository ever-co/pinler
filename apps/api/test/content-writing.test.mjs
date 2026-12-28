import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { test } from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';

process.env.PINLER_WRITER_MODULES = fileURLToPath(new URL('./fixtures/test-writer.cjs', import.meta.url));
const { createApp } = await import('../dist/app.js');

const filler = (count) => Array.from({ length: count }, (_, index) => 'word' + index).join(' ');
const article = {
  title: 'How to cut salon no-shows',
  metaDescription: 'Why salon clients miss appointments, and the reminder and deposit habits that bring the empty slots back.',
  markdown: 'Salon no-shows cost a chair a full slot.\n\n## Reminders\n\n' + filler(320),
};
const reply = (text) => async () => ({ text, model: 'test-model', inputTokens: 900, outputTokens: 1400 });

async function start(t) {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  globalThis.testWriter = { requests: [], answer: reply(JSON.stringify(article)) };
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
  async function finished(headline) {
    for (let attempt = 0; attempt < 200; attempt++) {
      const job = await request('GET', path + '/headlines/' + headline.id + '/writing');
      if (job.body.state === 'done' || job.body.state === 'failed') return job.body;
      await delay(50);
    }
    throw new Error('The writing job did not finish.');
  }
  return { request, beta, path, first, second, finished };
}

const connect = (request) => request('PATCH', '/providers/test-writer/settings', { credentials: { apiKey: 'workspace-key' } });

test('Pinler writes a scheduled headline with the model the workspace connected', { timeout: 60000 }, async t => {
  const { request, beta, path, first, finished } = await start(t);
  const write = (headline, writerId, token) =>
    request('POST', path + '/headlines/' + headline.id + '/write', { writerId }, token);
  const listed = (await request('GET', '/writers')).body;
  assert.equal(listed.find(writer => writer.id === 'test-writer').configured, false);
  assert.ok(listed.some(writer => writer.id === 'claude'));
  const unconnected = await write(first, 'test-writer');
  assert.equal(unconnected.status, 409);
  assert.equal(unconnected.body.message, 'Connect Test writer with an API key first.');
  assert.equal((await connect(request)).status, 200);
  assert.equal((await request('GET', '/writers')).body.find(writer => writer.id === 'test-writer').configured, true);
  assert.ok(!(await request('GET', '/providers')).body.some(provider => provider.id === 'test-writer'));
  assert.equal((await write(first, 'unknown-model')).status, 404);
  assert.equal((await write(first, 'Not An Id')).status, 400);
  assert.equal((await write(first, 'test-writer', beta)).status, 404);

  let release;
  const held = new Promise(resolve => { release = resolve; });
  globalThis.testWriter.answer = async () => {
    await held;
    return reply(JSON.stringify(article))();
  };
  const queued = await write(first, 'test-writer');
  assert.equal(queued.status, 202);
  assert.equal(queued.body.headlineId, first.id);
  assert.equal((await request('GET', path + '/headlines/' + first.id)).body.state, 'writing');
  const queue = (await request('GET', path + '/queue')).body.items;
  assert.equal(queue[0].id, first.id);
  assert.equal(queue[0].writing.writerId, 'test-writer');
  assert.ok(['queued', 'running'].includes(queue[0].writing.state));
  assert.equal(queue[1].writing, null);
  assert.equal((await write(first, 'test-writer')).body.id, queued.body.id);
  release();
  const job = await finished(first);
  assert.equal(job.state, 'done');
  assert.equal(job.error, null);
  assert.deepEqual([job.model, job.inputTokens, job.outputTokens], ['test-model', 900, 1400]);
  assert.equal((await request('GET', path + '/headlines/' + first.id + '/writing', undefined, beta)).status, 404);

  const written = (await request('GET', path + '/articles/' + job.articleId)).body;
  assert.deepEqual([written.title, written.origin, written.state, written.revision], [article.title, 'pinler', 'draft', 1]);
  assert.deepEqual(written.sources, []);
  assert.equal(written.headline.state, 'written');
  assert.equal(globalThis.testWriter.requests.length, 1);
  const { request: sent, key } = globalThis.testWriter.requests[0];
  assert.equal(key, 'workspace-key');
  const [system, user] = sent.messages;
  assert.equal(system.role, 'system');
  assert.match(system.content, /Never name Acme Booking\./);
  assert.match(system.content, /Write for Salon owners\./);
  assert.match(system.content, /medical advice/);
  assert.match(system.content, /give no statistics, prices, dates, quotes or links/);
  assert.match(user.content, /^Headline: How to cut no-shows at a salon\nSearch query: salon no-shows/);
  assert.equal(sent.schema.additionalProperties, false);
  assert.deepEqual(sent.schema.required, ['title', 'metaDescription', 'markdown']);
  assert.equal((await write(first, 'test-writer')).status, 409);
});

test('a failed attempt hands the headline back to the queue', { timeout: 60000 }, async t => {
  const { request, path, first, second, finished } = await start(t);
  await connect(request);
  const write = (headline) => request('POST', path + '/headlines/' + headline.id + '/write', { writerId: 'test-writer' });
  globalThis.testWriter.answer = async () => { throw new Error('Test writer is over its rate limit.'); };
  const queued = await write(first);
  const failed = await finished(first);
  assert.equal(failed.state, 'failed');
  assert.equal(failed.error, 'Test writer is over its rate limit.');
  assert.equal(failed.articleId, null);
  assert.equal((await request('GET', path + '/headlines/' + first.id)).body.state, 'scheduled');
  const failedItem = (await request('GET', path + '/queue')).body.items.find(item => item.id === first.id);
  assert.deepEqual([failedItem.writing.state, failedItem.writing.error], ['failed', 'Test writer is over its rate limit.']);

  globalThis.testWriter.answer = reply('Here is your article about salons.');
  await write(first);
  assert.match((await finished(first)).error, /something other than an article/);

  globalThis.testWriter.answer = reply(JSON.stringify(article));
  assert.equal((await write(first)).body.id, queued.body.id);
  const done = await finished(first);
  assert.equal(done.state, 'done');
  assert.equal(done.error, null);

  await request('POST', path + '/headlines/' + second.id + '/decline');
  const declined = await write(second);
  assert.equal(declined.status, 409);
  assert.match(declined.body.message, /Only a scheduled headline can be written/);
});

test('the writing worker claims no more jobs once shutdown starts', async () => {
  const { ContentWriter } = await import('../dist/content-writing.service.js');
  let claims = 0;
  let worker;
  const writing = {
    failStale: async () => {},
    claim: async () => {
      claims += 1;
      if (claims === 1) void worker.beforeApplicationShutdown();
      if (claims > 3) return undefined;
      return { job: { id: 'job-' + claims }, tenant: 'alpha' };
    },
    write: async () => {},
  };
  worker = new ContentWriter(writing);
  await worker.wake();
  assert.equal(claims, 1);
});
