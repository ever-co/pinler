import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { test } from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';
import { eq } from 'drizzle-orm';

process.env.PINLER_WRITER_MODULES = fileURLToPath(new URL('./fixtures/test-writer.cjs', import.meta.url));
const { createApp } = await import('../dist/app.js');
const { ContentToolWriter, ContentToolWritingService } = await import('../dist/content-tool-writing.service.js');
const { ResearchDatabase } = await import('../dist/database.js');
const { contentToolJobs } = await import('../dist/schema.js');

const filler = (count) => Array.from({ length: count }, (_, index) => 'word' + index).join(' ');
const body = 'Salon clients usually tip 15 to 20 percent of the service price.\n\n## Tips\n\n' + filler(320);
const meta = 'How much salon clients tip, and how a salon can show the tip on the booking without awkward moments.';
const calculator = '<label>Service price <input id="p" type="number" value="60"></label>'
  + '<button type="button" id="go">Work out the tip</button><p id="o" aria-live="polite"></p>'
  + '<script>go.onclick = () => { o.textContent = "Tip: " + Number(p.value) * 0.2; };</script>';
const answer = (fields) => JSON.stringify({ title: 'Salon tip calculator', html: calculator, height: 260, ...fields });
const reply = (text) => async () => ({ text, model: 'test-model', inputTokens: 700, outputTokens: 900 });
const ask = { writerId: 'test-writer', description: 'A tip calculator for salon bookings' };

async function start(t) {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  globalThis.testWriter = { requests: [], answer: reply(answer()) };
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, payload, token = alpha) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json' },
      body: payload === undefined ? undefined : JSON.stringify(payload) });
    const text = await response.text();
    return { status: response.status, body: text ? JSON.parse(text) : undefined };
  }
  const project = (await request('POST', '/projects', { name: 'Slotwise', domain: 'slotwise.example.com', language: 'fr' })).body;
  const path = '/projects/' + project.id + '/content';
  const added = await request('POST', path + '/headlines', { headlines: [{ headline: 'How much to tip at a salon' }] });
  const headline = added.body.inserted[0].id;
  const created = (await request('POST', path + '/headlines/' + headline + '/article',
    { metaDescription: meta, markdown: body })).body;
  const article = path + '/articles/' + created.id;
  const write = (payload = ask, token = alpha) => request('POST', article + '/tool/write', payload, token);
  async function finished() {
    for (let attempt = 0; attempt < 200; attempt++) {
      const read = (await request('GET', article)).body;
      const state = read.toolWriting?.state;
      if (state === 'done' || state === 'failed') return read;
      await delay(50);
    }
    throw new Error('The mini-tool writing job did not finish.');
  }
  return { app, request, beta, path, article, created, write, finished };
}

const connect = (request) => request('PATCH', '/providers/test-writer/settings', { credentials: { apiKey: 'workspace-key' } });

test('Pinler writes a mini-tool that becomes a new version to approve', { timeout: 60000 }, async t => {
  const { request, beta, path, article, created, write, finished } = await start(t);
  assert.equal(created.toolWriting, null);
  const unconnected = await write();
  assert.deepEqual([unconnected.status, unconnected.body.message], [409, 'Connect Test writer with an API key first.']);
  assert.equal((await connect(request)).status, 200);
  assert.equal((await write(ask, beta)).status, 404);
  assert.equal((await request('POST', path + '/articles/' + randomUUID() + '/tool/write', ask)).status, 404);
  assert.equal((await write({ ...ask, writerId: 'unknown-model' })).status, 404);
  assert.equal((await write({ ...ask, description: '  ' })).status, 400);
  const long = await write({ ...ask, description: 'x'.repeat(301) });
  assert.deepEqual([long.status, long.body.message], [400, ['Say what the mini-tool should do in 1 to 300 characters.']]);
  assert.equal((await write({ ...ask, height: 90 })).status, 400);
  assert.equal((await write({ ...ask, revision: 1 })).status, 400);
  assert.equal(globalThis.testWriter.requests.length, 0);

  let release;
  const held = new Promise(resolve => { release = resolve; });
  globalThis.testWriter.answer = async () => {
    await held;
    return reply(answer())();
  };
  const queued = await write({ ...ask, description: '  A tip calculator for salon bookings  ' });
  assert.equal(queued.status, 202, JSON.stringify(queued.body));
  assert.deepEqual([queued.body.articleId, queued.body.writerId, queued.body.description, queued.body.height,
    queued.body.revision, queued.body.state, queued.body.savedRevision], [created.id, 'test-writer',
    'A tip calculator for salon bookings', null, 1, 'queued', null]);
  assert.equal(queued.body.projectId, undefined);
  const during = (await request('GET', article)).body;
  assert.ok(['queued', 'running'].includes(during.toolWriting.state));
  const again = await write();
  assert.equal(again.status, 409);
  assert.match(again.body.message, /already writing a mini-tool for this article\. Read the article to follow it/);
  release();

  const done = await finished();
  assert.deepEqual([done.toolWriting.state, done.toolWriting.error, done.toolWriting.checks, done.toolWriting.savedRevision],
    ['done', null, [], 2]);
  assert.deepEqual([done.toolWriting.model, done.toolWriting.inputTokens, done.toolWriting.outputTokens],
    ['test-model', 700, 900]);
  assert.ok(done.toolWriting.startedAt && done.toolWriting.finishedAt);
  assert.deepEqual(done.tool, { title: 'Salon tip calculator', html: calculator, height: 260 });
  assert.deepEqual([done.revision, done.origin, done.state], [2, 'pinler', 'draft']);
  assert.ok(done.toolPage.endsWith('<body>' + calculator + '</body></html>'));
  assert.notEqual(done.contentHash, created.contentHash);
  const versions = (await request('GET', article + '/versions')).body;
  assert.deepEqual(versions.map(version => [version.revision, version.origin, version.toolTitle]),
    [[2, 'pinler', 'Salon tip calculator'], [1, 'manual', null]]);
  assert.equal((await request('GET', path + '/published')).body.length, 0);

  assert.equal(globalThis.testWriter.requests.length, 1);
  const { request: sent, key } = globalThis.testWriter.requests[0];
  assert.equal(key, 'workspace-key');
  assert.deepEqual(sent.schema.required, ['title', 'html', 'height']);
  const [system, user] = sent.messages;
  assert.match(system.content, /Write every word the visitor reads in fr, the language of the article\./);
  assert.match(user.content, /^The tool to write: A tip calculator for salon bookings\n/);
  assert.match(user.content, /<article>\n# How much to tip at a salon\n\nSalon clients usually tip 15 to 20 percent/);

  globalThis.testWriter.answer = reply(answer({ height: 400 }));
  const sized = await write({ ...ask, height: 640 });
  assert.equal(sized.status, 202);
  assert.equal(sized.body.id, queued.body.id);
  assert.deepEqual([sized.body.revision, sized.body.savedRevision, sized.body.model], [2, null, null]);
  const resized = await finished();
  assert.deepEqual([resized.tool.height, resized.revision, resized.toolWriting.savedRevision], [640, 3, 3]);
  const approved = await request('POST', article + '/approve', { contentHash: resized.contentHash });
  assert.equal(approved.status, 200, JSON.stringify(approved.body));
});

test('a tool the checks would hold, or an answer that is not a tool, leaves the article as it was', { timeout: 60000 }, async t => {
  const { request, path, article, write, finished } = await start(t);
  await connect(request);
  globalThis.testWriter.answer = reply(answer({ html: '<p id="o"></p><script>fetch("/rates").then(r => r.text())</script>' }));
  assert.equal((await write()).status, 202);
  const blocked = await finished();
  assert.equal(blocked.toolWriting.state, 'failed');
  assert.equal(blocked.toolWriting.error, 'The mini-tool the model wrote was not saved. The mini-tool calls the network '
    + '(fetch), which its frame blocks. A tool works only with what the visitor enters. Ask again.');
  assert.deepEqual(blocked.toolWriting.checks.map(check => [check.code, check.severity]), [['tool-network', 'blocking']]);
  assert.deepEqual([blocked.revision, blocked.tool, blocked.toolWriting.savedRevision], [1, null, null]);
  assert.deepEqual([blocked.toolWriting.model, blocked.toolWriting.outputTokens], ['test-model', 900]);

  await request('PUT', path + '/settings', { excludedCompetitors: ['Acme Booking'], avoid: [] });
  globalThis.testWriter.answer = reply(answer({ title: 'Cheaper than Acme Booking' }));
  await write();
  const named = await finished();
  assert.deepEqual(named.toolWriting.checks.map(check => check.code), ['excluded-competitor']);
  assert.equal(named.revision, 1);

  globalThis.testWriter.answer = reply('Here is a tip calculator for your salon.');
  await write();
  const unreadable = await finished();
  assert.equal(unreadable.toolWriting.error,
    'The model answered with something other than a mini-tool. Ask again, or describe the tool in other words.');
  assert.deepEqual(unreadable.toolWriting.checks, []);

  globalThis.testWriter.answer = async () => { throw new Error('Test writer is over its rate limit.'); };
  await write();
  const limited = await finished();
  assert.deepEqual([limited.toolWriting.error, limited.toolWriting.model], ['Test writer is over its rate limit.', null]);

  globalThis.testWriter.answer = reply(answer({ html: '<form><label>Price <input name="p"></label></form>' }));
  await write();
  const warned = await finished();
  assert.equal(warned.toolWriting.state, 'done');
  assert.equal(warned.revision, 2);
  assert.ok(warned.checks.some(check => check.code === 'tool-form' && check.severity === 'warning'));
  assert.equal((await request('GET', path + '/articles')).body[0].toolTitle, 'Salon tip calculator');
});

test('a tool changed by someone else while Pinler writes one is kept, and edits to the text are not', { timeout: 60000 }, async t => {
  const { request, article, write, finished } = await start(t);
  await connect(request);
  let release;
  let held = new Promise(resolve => { release = resolve; });
  globalThis.testWriter.answer = async () => {
    await held;
    return reply(answer())();
  };
  await write();
  const mine = await request('PUT', article + '/tool', { revision: 1, title: 'My own calculator', html: calculator });
  assert.equal(mine.status, 200, JSON.stringify(mine.body));
  release();
  const kept = await finished();
  assert.equal(kept.toolWriting.state, 'failed');
  assert.equal(kept.toolWriting.error,
    'Someone changed the mini-tool while Pinler wrote one, so the article keeps theirs. Ask again to replace it.');
  assert.deepEqual([kept.revision, kept.tool.title], [2, 'My own calculator']);

  held = new Promise(resolve => { release = resolve; });
  await write();
  const edited = await request('PATCH', article, { revision: 2, markdown: body + '\n\nOne more line.' });
  assert.equal(edited.status, 200, JSON.stringify(edited.body));
  release();
  const saved = await finished();
  assert.equal(saved.toolWriting.state, 'done');
  assert.deepEqual([saved.revision, saved.tool.title, saved.toolWriting.revision, saved.toolWriting.savedRevision],
    [4, 'Salon tip calculator', 2, 4]);
  assert.ok(saved.markdown.endsWith('One more line.'));
});

test('a tool job left running by a crashed process fails instead of being asked again', { timeout: 60000 }, async t => {
  const { app, request, write, finished } = await start(t);
  await connect(request);
  let calls = 0;
  globalThis.testWriter.answer = (sent) => {
    calls += 1;
    return new Promise((resolve, reject) => sent.signal.addEventListener('abort', () => reject(new Error('Stopped.'))));
  };
  const queued = (await write()).body;
  for (let attempt = 0; attempt < 100 && calls === 0; attempt++) await delay(20);
  assert.equal(calls, 1);
  const { db } = app.get(ResearchDatabase);
  await db.update(contentToolJobs).set({ startedAt: new Date(Date.now() - 2 * 3600_000) }).where(eq(contentToolJobs.id, queued.id));
  await app.get(ContentToolWritingService).failStale();
  const failed = await finished();
  assert.equal(failed.toolWriting.state, 'failed');
  assert.match(failed.toolWriting.error, /^Writing the mini-tool was interrupted\. Check the model usage on your account/);
  await app.get(ContentToolWriter).wake();
  assert.equal(calls, 1);
});

test('the mini-tool worker claims no more jobs once shutdown starts', async () => {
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
  worker = new ContentToolWriter(writing);
  await worker.wake();
  assert.equal(claims, 1);
});
