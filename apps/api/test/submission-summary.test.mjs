import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

process.env.PINLER_WRITER_MODULES = fileURLToPath(new URL('./fixtures/test-writer.cjs', import.meta.url));
const { createApp } = await import('../dist/app.js');

const list = { schemaVersion: 1, revision: 1, id: 'github:example-org/awesome-research', kind: 'curated-list',
  name: 'Awesome Research', url: 'https://github.com/example-org/awesome-research', topics: ['research'], accepts: ['saas'],
  method: 'github-pull-request', automation: 'prepared',
  target: { layout: 'markdown-list', repository: 'example-org/awesome-research', file: 'README.md', sections: 'by-heading',
    ordering: 'alphabetical' },
  entry: { template: '[{{name}}]({{url}}) - {{summary}}', summaryMaxLength: 60 }, pullRequest: { title: 'Add {{name}}' },
  policy: { generatedText: 'allowed', checklist: ['End the description with a period.'] }, verifiedAt: '2026-12-07',
  staleAfterDays: 365 };
const directory = (id, name, generatedText) => ({ schemaVersion: 1, revision: 1, id, kind: 'directory', name,
  url: 'https://' + id.split(':')[1] + '.example.com', topics: ['research tools'], accepts: ['saas'], method: 'web-form',
  automation: 'prepared', form: { url: 'https://' + id.split(':')[1] + '.example.com/submit' }, policy: { generatedText },
  verifiedAt: '2026-12-07', staleAfterDays: 365 });
const form = directory('directory:research-finder', 'Research Finder', 'allowed');
const strict = directory('directory:hand-written', 'Hand Written', 'forbidden');
const readme = ['# Awesome Research', '', '## Tools', '', '- [Alpha](https://alpha.example.com) - First.', ''].join('\n');
const reply = (summary) => async () => ({ text: JSON.stringify({ summary }), model: 'test-model', inputTokens: 210, outputTokens: 30 });

function githubFixture() {
  const json = (response, status, body) => {
    response.writeHead(status, { 'content-type': 'application/json' });
    response.end(JSON.stringify(body));
  };
  return createServer((request, response) => {
    const path = new URL(request.url, 'http://fixture').pathname;
    if (path === '/search/issues') return json(response, 200, { items: [] });
    if (path === '/repos/example-org/awesome-research') return json(response, 200, { default_branch: 'main' });
    if (path !== '/repos/example-org/awesome-research/contents/README.md') return json(response, 404, { message: 'Not Found' });
    json(response, 200, { type: 'file', sha: 'blob-1', size: readme.length, encoding: 'base64',
      content: Buffer.from(readme).toString('base64') });
  });
}

async function start(t) {
  const token = randomBytes(32).toString('hex');
  const other = randomBytes(32).toString('hex');
  const folder = mkdtempSync(join(tmpdir(), 'pinler-summary-'));
  const files = [list, form, strict].map((playbook, index) => {
    const file = join(folder, index + '.json');
    writeFileSync(file, JSON.stringify(playbook));
    return file;
  });
  const github = githubFixture();
  await new Promise(resolve => github.listen(0, '127.0.0.1', resolve));
  t.after(() => github.close());
  process.env.PINLER_GITHUB_API_URL = 'http://127.0.0.1:' + github.address().port;
  delete process.env.PINLER_GITHUB_READ_TOKEN;
  process.env.PINLER_DESTINATION_FILES = files.join(',');
  process.env.PINLER_API_KEYS = JSON.stringify({ research: token, other });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.PINLER_DB_DRIVER;
  delete process.env.DATABASE_URL;
  globalThis.testWriter = { requests: [], answer: reply('Tracks research evidence for small teams.') };
  const app = await createApp();
  t.after(async () => {
    await app.close();
    rmSync(folder, { recursive: true, force: true });
    delete process.env.PINLER_DESTINATION_FILES;
    delete process.env.PINLER_GITHUB_API_URL;
  });
  await app.listen(0, '127.0.0.1');
  const origin = (await app.getUrl()) + '/v1';
  async function call(method, path, body, key = token) {
    const response = await fetch(origin + path, { method, body: body === undefined ? undefined : JSON.stringify(body),
      headers: { Authorization: 'Bearer ' + key, 'content-type': 'application/json' } });
    return { status: response.status, body: await response.json() };
  }
  const project = (await call('POST', '/projects', { name: 'Research desk', domain: 'research-desk.example.com' })).body;
  const path = '/projects/' + project.id;
  const saved = await call('PUT', path + '/profile', { name: 'Research desk', kind: 'saas', summary: 'Tracks research evidence.',
    description: 'A hosted research tracker for small teams.', websiteUrl: 'https://research-desk.example.com',
    pricing: 'freemium', openSource: false, categories: ['research'] });
  assert.equal(saved.status, 200);
  const prepare = async (destinationId, section) => {
    const prepared = await call('POST', path + '/submissions', { destinationId, section });
    assert.equal(prepared.status, 201);
    return prepared.body;
  };
  const suggest = (submission, writerId = 'test-writer', key) =>
    call('POST', path + '/submissions/' + submission.id + '/summary-suggestion', { writerId }, key);
  return { call, other, path, prepare, suggest };
}

test('the connected model writes a summary within the destination\'s limit without saving it', { timeout: 120000 }, async t => {
  const { call, other, path, prepare, suggest } = await start(t);
  const entry = await prepare(list.id, 'Tools');
  const unconnected = await suggest(entry);
  assert.equal(unconnected.status, 409);
  assert.equal(unconnected.body.message, 'Connect Test writer with an API key first.');
  assert.equal(globalThis.testWriter.requests.length, 0);
  assert.equal((await call('PATCH', '/providers/test-writer/settings', { credentials: { apiKey: 'workspace-key' } })).status, 200);
  assert.equal((await suggest(entry, 'Not A Writer')).status, 400);
  assert.equal((await suggest(entry, 'test-writer', other)).status, 404);

  const written = await suggest(entry);
  assert.equal(written.status, 200);
  assert.deepEqual(written.body, { writerId: 'test-writer', summary: 'Tracks research evidence for small teams.',
    entry: '[Research desk](https://research-desk.example.com) - Tracks research evidence for small teams.', maxLength: 60,
    model: 'test-model', inputTokens: 210, outputTokens: 30 });
  const { request: sent, key } = globalThis.testWriter.requests[0];
  assert.equal(key, 'workspace-key');
  assert.equal(sent.maxTokens, 1024);
  assert.deepEqual(sent.schema.required, ['summary']);
  assert.match(sent.messages[0].content, /Awesome Research, a curated list about research/);
  assert.match(sent.messages[0].content, /at most 60 characters/);
  assert.match(sent.messages[0].content, /The destination asks: End the description with a period\./);
  assert.match(sent.messages[1].content, /Summary: Tracks research evidence\.\nDescription: A hosted research tracker/);
  const untouched = (await call('GET', path + '/submissions/' + entry.id)).body;
  assert.equal(untouched.entryOverride, null);
  assert.equal(untouched.contentHash, entry.contentHash);

  const kept = await call('PATCH', path + '/submissions/' + entry.id, { entry: written.body.entry });
  assert.equal(kept.status, 200);
  assert.equal(kept.body.change.entry, '- ' + written.body.entry);
  assert.deepEqual(kept.body.problems, []);

  const listing = await prepare(form.id);
  globalThis.testWriter.answer = reply('Research evidence tracker\nfor small teams.');
  const own = await suggest(listing);
  assert.equal(own.status, 200);
  assert.equal(own.body.entry, 'Research evidence tracker for small teams.');
  assert.equal(own.body.maxLength, 500);
  assert.match(globalThis.testWriter.requests.at(-1).request.messages[0].content, /Research Finder, a directory about research tools/);
});

test('a summary the model cannot give, or a destination that refuses one, says so', { timeout: 120000 }, async t => {
  const { call, path, prepare, suggest } = await start(t);
  assert.equal((await call('PATCH', '/providers/test-writer/settings', { credentials: { apiKey: 'workspace-key' } })).status, 200);
  const entry = await prepare(list.id, 'Tools');
  globalThis.testWriter.answer = reply('Tracks research evidence, sources and decisions for small product teams.');
  const long = await suggest(entry);
  assert.equal(long.status, 502);
  assert.equal(long.body.message, 'The model wrote 72 characters and this destination takes up to 60. Ask again or write it yourself.');
  globalThis.testWriter.answer = async () => ({ text: 'Here is a summary.' });
  assert.equal((await suggest(entry)).body.message, 'The model answered with something other than a summary. Try again.');
  globalThis.testWriter.answer = async () => { throw new Error('Test writer is over its rate limit.'); };
  const limited = await suggest(entry);
  assert.equal(limited.status, 502);
  assert.equal(limited.body.message, 'Test writer is over its rate limit.');

  const asked = globalThis.testWriter.requests.length;
  const handWritten = await prepare(strict.id);
  assert.equal(handWritten.destination.generatedText, 'forbidden');
  assert.equal(entry.destination.generatedText, 'allowed');
  const refused = await suggest(handWritten);
  assert.equal(refused.status, 409);
  assert.equal(refused.body.message, 'Hand Written refuses generated text. Write its summary in your own words.');
  assert.equal((await call('POST', path + '/submissions/' + entry.id + '/withdraw', {})).status, 200);
  const closed = await suggest(entry);
  assert.equal(closed.status, 409);
  assert.equal(closed.body.message, 'Only a submission that has not been sent can get a new summary.');
  assert.equal(globalThis.testWriter.requests.length, asked);
});
