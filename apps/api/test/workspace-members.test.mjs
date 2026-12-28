import test from 'node:test';
import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { workspaceMembers } from '../dist/auth-schema.js';
import { testMailbox } from './fixtures/account-identity.mjs';

test('a signed-in person works in a workspace they joined, with the rights of their role', { timeout: 60_000 }, async t => {
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  delete process.env.PINLER_AUTH_WORKSPACE_BINDINGS;
  const mailbox = await testMailbox();
  t.after(() => mailbox.close());
  const origin = 'http://localhost:14387';
  const suffix = randomUUID();
  const operator = 'pnl_' + randomBytes(32).toString('base64url');
  Object.assign(process.env, { NODE_ENV: 'test', PINLER_API_KEYS: JSON.stringify({ operator }), PINLER_DATA_DIR: 'memory://',
    PINLER_AUTH_URL: origin, PINLER_AUTH_SECRET: randomBytes(40).toString('hex'),
    PINLER_AUTH_SMTP_URL: mailbox.url, PINLER_AUTH_EMAIL_FROM: 'Pinler <local@example.test>',
    PINLER_AUTH_RELAY_SECRET: randomBytes(36).toString('hex') });
  const app = await createApp();
  await app.listen(0, '127.0.0.1');
  t.after(() => app.close());
  const api = await app.getUrl();
  const storage = app.get(ResearchDatabase);
  function send(path, method, body, headers = {}) {
    const payload = body === undefined ? undefined : JSON.stringify(body);
    return fetch(api + path, { method, redirect: 'manual', headers: { origin, 'content-type': 'application/json', ...headers }, body: payload });
  }
  let n = 0;
  async function signIn(email) {
    n += 1;
    const ipHeaders = { 'x-pinler-client-ip': '192.0.2.' + n, 'x-pinler-auth-relay': process.env.PINLER_AUTH_RELAY_SECRET };
    assert.equal((await send('/api/auth/sign-in/magic-link', 'POST', { email, callbackURL: '/' }, ipHeaders)).status, 200);
    const result = await send(mailbox.latestPath('/magic-link/verify'), 'GET', undefined, ipHeaders);
    const cookie = result.headers.getSetCookie().find(value => value.startsWith('pinler-id.session_token=')).split(';')[0];
    const authorization = 'PinlerSession ' + cookie.slice(cookie.indexOf('=') + 1);
    const call = (path, method = 'GET', body, workspace) => {
      const headers = { authorization };
      if (workspace !== undefined) headers['x-pinler-workspace'] = workspace;
      return send('/v1/' + path, method, body, headers);
    };
    const { userId, tenant } = await (await call('auth/session')).json();
    return { userId, tenant, call };
  }
  const names = async response => (await response.json()).map(project => project.name).sort();

  const owner = await signIn('owner-' + suffix + '@example.test');
  const editor = await signIn('editor-' + suffix + '@example.test');
  const viewer = await signIn('viewer-' + suffix + '@example.test');
  const shared = owner.tenant;
  assert.equal((await owner.call('projects', 'POST', { name: 'Shared site', domain: 'shared.example.test' })).status, 201);
  assert.equal((await editor.call('projects', 'POST', { name: 'Editor site', domain: 'editor.example.test' })).status, 201);

  assert.deepEqual(await names(await editor.call('projects')), ['Editor site']);
  assert.deepEqual(await names(await editor.call('projects', 'GET', undefined, editor.tenant)), ['Editor site']);
  const outsider = await editor.call('projects', 'GET', undefined, shared);
  assert.equal(outsider.status, 403);
  assert.equal((await outsider.json()).message, 'You are not a member of this workspace.');
  for (const invalid of ['', 'Has Spaces', 'user:short', 'a'.repeat(81), 'two,workspaces'])
    assert.equal((await editor.call('projects', 'GET', undefined, invalid)).status, 400, invalid);

  await storage.db.insert(workspaceMembers).values([
    { tenant: shared, userId: owner.userId, role: 'owner' },
    { tenant: shared, userId: editor.userId, role: 'editor', invitedBy: owner.userId },
    { tenant: shared, userId: viewer.userId, role: 'viewer', invitedBy: owner.userId },
  ]);
  assert.deepEqual(await names(await editor.call('projects', 'GET', undefined, shared)), ['Shared site']);
  const added = await editor.call('projects', 'POST', { name: 'Added by editor', domain: 'added.example.test' }, shared);
  assert.equal(added.status, 201);
  assert.deepEqual(await names(await owner.call('projects')), ['Added by editor', 'Shared site']);
  assert.deepEqual(await names(await editor.call('projects')), ['Editor site']);

  assert.deepEqual(await names(await viewer.call('projects', 'GET', undefined, shared)), ['Added by editor', 'Shared site']);
  const denied = await viewer.call('projects', 'POST', { name: 'Unwanted', domain: 'unwanted.example.test' }, shared);
  assert.equal(denied.status, 403);
  assert.equal((await denied.json()).message, 'Viewers can read this workspace but not change it.');
  const tool = await viewer.call('public-tools/readability', 'POST', { text: 'The cat sat. The dog ran.' }, shared);
  assert.equal(tool.status, 200, 'a free tool changes nothing in the workspace');
  assert.equal((await viewer.call('projects', 'POST', { name: 'Own site', domain: 'own.example.test' })).status, 201);
  assert.deepEqual(await names(await viewer.call('projects')), ['Own site']);

  const settings = 'providers/dataforseo/settings';
  assert.equal((await editor.call(settings, 'GET', undefined, shared)).status, 200);
  const keyChange = await editor.call(settings, 'PATCH', { enabled: false }, shared);
  assert.equal(keyChange.status, 403);
  assert.equal((await keyChange.json()).message, 'Only an owner of this workspace can change its connections and keys.');
  assert.equal((await editor.call(settings, 'DELETE', undefined, shared)).status, 403);
  assert.equal((await editor.call('providers/google-search-console/oauth/start', 'POST', {}, shared)).status, 403);
  assert.equal((await editor.call('github-connection', 'PUT', { token: 'ghp_' + 'a'.repeat(36) }, shared)).status, 403);
  assert.equal((await editor.call('github-connection', 'DELETE', undefined, shared)).status, 403);
  assert.equal((await owner.call(settings, 'DELETE')).status, 200);
  assert.equal((await editor.call(settings, 'DELETE')).status, 200);

  const machine = await send('/v1/projects', 'GET', undefined, { authorization: 'Bearer ' + operator, 'x-pinler-workspace': shared });
  assert.equal(machine.status, 200);
  assert.deepEqual(await names(machine), []);
});
