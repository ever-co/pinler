import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { providerConnections } from '../dist/schema.js';

const good = 'ghp_' + 'a'.repeat(36);
const readOnly = 'ghp_' + 'b'.repeat(36);
const expired = 'ghp_' + 'c'.repeat(36);

function githubFixture() {
  const seen = [];
  const server = createServer((request, response) => {
    seen.push(request.method + ' ' + request.url);
    const token = (request.headers.authorization ?? '').replace('Bearer ', '');
    if (request.method !== 'GET' || request.url !== '/user' || token === expired) {
      response.writeHead(401, { 'content-type': 'application/json' });
      return response.end(JSON.stringify({ message: 'Bad credentials' }));
    }
    const scopes = token === good ? 'public_repo, read:user' : 'read:user';
    response.writeHead(200, { 'content-type': 'application/json', 'x-oauth-scopes': scopes });
    response.end(JSON.stringify({ login: 'maker' }));
  });
  return { server, seen };
}

test('a workspace connects one GitHub account with a classic token and never shows it again', { timeout: 60000 }, async t => {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  const github = githubFixture();
  await new Promise(resolve => github.server.listen(0, '127.0.0.1', resolve));
  process.env.PINLER_GITHUB_API_URL = 'http://127.0.0.1:' + github.server.address().port;
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(async () => {
    await app.close();
    github.server.close();
    delete process.env.PINLER_GITHUB_API_URL;
    delete process.env.PINLER_CREDENTIALS_SECRET;
  });
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, body, token = alpha) {
    const response = await fetch(origin + '/v1/github-connection', { method,
      headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body) });
    return { status: response.status, body: await response.json() };
  }

  assert.deepEqual((await request('GET')).body, { connected: false, login: null, connectedAt: null, storageAvailable: true });
  assert.equal((await request('PUT', { token: 'not a token at all' })).status, 400);
  const fineGrained = await request('PUT', { token: 'github_pat_' + 'd'.repeat(40) });
  assert.equal(fineGrained.status, 400);
  assert.match(fineGrained.body.message, /fine-grained/);
  assert.equal((await request('PUT', { token: 'xyz_' + 'e'.repeat(36) })).status, 400);
  assert.match((await request('PUT', { token: expired })).body.message, /refused this token/);
  assert.match((await request('PUT', { token: readOnly })).body.message, /public_repo/);
  assert.equal(github.seen.length, 2, 'only well-formed classic tokens reach GitHub');

  const connected = await request('PUT', { token: good });
  assert.equal(connected.status, 200);
  assert.equal(connected.body.connected, true);
  assert.equal(connected.body.login, 'maker');
  assert.ok(connected.body.connectedAt);
  assert.ok(!JSON.stringify(connected.body).includes(good));
  assert.ok(!JSON.stringify((await request('GET')).body).includes(good));
  const [row] = await app.get(ResearchDatabase).db.select().from(providerConnections);
  assert.equal(row.providerId, 'github');
  assert.ok(row.sealedCredentials && !row.sealedCredentials.includes(good));
  assert.equal((await request('GET', undefined, beta)).body.connected, false);
  const providers = await fetch(origin + '/v1/providers', { headers: { authorization: 'Bearer ' + alpha } });
  assert.ok(!(await providers.json()).some(provider => provider.id === 'github'));

  assert.equal((await request('PUT', { token: good })).body.login, 'maker');
  const disconnected = await request('DELETE');
  assert.deepEqual([disconnected.status, disconnected.body.connected, disconnected.body.login], [200, false, null]);
  assert.equal((await request('GET')).body.connected, false);
});
