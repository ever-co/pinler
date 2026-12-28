import { test } from 'node:test';
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { createApp } from '../dist/app.js';
import { testIssuer, testMailbox } from './fixtures/account-identity.mjs';
import { BrowserAuth } from '../dist/browser-auth.js';
import { ResearchDatabase } from '../dist/database.js';

test('Ever ID, verified email and a single-use mail link open isolated research workspaces', { timeout: 60000 }, async t => {
  const issuer = await testIssuer(), mailbox = await testMailbox();
  t.after(async () => { await issuer.close(); await mailbox.close(); });
  const nativeDb = process.env.PINLER_ACCOUNT_TEST_DATABASE_URL;
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  if (nativeDb) {
    const uri = new URL(nativeDb);
    assert.equal(uri.hostname, '127.0.0.1'); assert.equal(uri.pathname, '/pinler_identity_test');
    process.env.DATABASE_URL = nativeDb;
  }
  const publicUrl = 'http://localhost:14381';
  const operator = randomBytes(36).toString('base64url');
  Object.assign(process.env, {
    NODE_ENV: 'test', PINLER_API_KEYS: JSON.stringify({ operator }), PINLER_DATA_DIR: 'memory://',
    PINLER_AUTH_URL: publicUrl, PINLER_AUTH_SECRET: randomBytes(40).toString('base64url'),
    PINLER_AUTH_SMTP_URL: mailbox.url, PINLER_AUTH_EMAIL_FROM: 'Pinler <research@example.test>',
    PINLER_EVER_ID_ISSUER: issuer.origin, PINLER_EVER_ID_CLIENT_ID: 'pinler', PINLER_EVER_ID_CLIENT_SECRET: 'fixture-client-secret',
    SEARCHAPI_API_KEY: 'fixture-operator-only', PINLER_AUTH_RELAY_SECRET: randomBytes(36).toString('hex'),
  });
  const app = await createApp(); await app.listen(0, '127.0.0.1');
  t.after(() => app.close()); const api = await app.getUrl();
  function client(ip) {
    const cookies = new Map();
    async function auth(path, body, overrides) {
      const headers = { 'content-type': 'application/json', origin: publicUrl, 'x-pinler-client-ip': ip,
        'x-pinler-auth-relay': process.env.PINLER_AUTH_RELAY_SECRET,
        cookie: [...cookies].map(([key, value]) => key + '=' + value).join('; '), ...overrides };
      const response = await fetch(api + path, { method: body === undefined ? 'GET' : 'POST', headers,
        redirect: 'manual', body: body === undefined ? undefined : JSON.stringify(body) });
      for (const value of response.headers.getSetCookie()) {
        const first = value.split(';')[0], separator = first.indexOf('=');
        cookies.set(first.slice(0, separator), first.slice(separator + 1));
      }
      return response;
    }
    const session = () => cookies.get('pinler-id.session_token');
    const read = (path, body) => fetch(api + '/v1/' + path, { method: body ? 'POST' : 'GET',
      headers: { authorization: 'PinlerSession ' + session(), 'content-type': 'application/json' },
      body: body && JSON.stringify(body) });
    async function everId(subject, email, claims) {
      const response = await auth('/api/auth/sign-in/social', { provider: 'ever-id', callbackURL: '/projects',
        disableRedirect: true });
      assert.equal(response.status, 200, await response.clone().text());
      const { url } = await response.json();
      const callback = issuer.authorize(url, publicUrl, subject, email, claims);
      const returned = await auth(callback);
      return { returned, callback };
    }
    return { auth, read, session, everId };
  }
  const alice = client('192.0.2.1'), bob = client('192.0.2.2'), carol = client('192.0.2.3');
  assert.deepEqual(await (await fetch(api + '/v1/auth/methods')).json(),
    { everId: true, emailPassword: true, magicLink: true, social: [] });
  const visitor = client('192.0.2.10');
  const registration = await visitor.auth('/api/auth/sign-in/social', { provider: 'ever-id', callbackURL: '/projects',
    disableRedirect: true, additionalParams: { prompt: 'create' } });
  assert.equal(registration.status, 200, await registration.clone().text());
  assert.equal(new URL((await registration.json()).url).searchParams.get('prompt'), 'create');
  for (const additionalParams of [{ prompt: 'login' }, { prompt: 'create', login_hint: 'one@example.test' }, ['create'], null]) {
    const refused = await visitor.auth('/api/auth/sign-in/social', { provider: 'ever-id', disableRedirect: true, additionalParams });
    assert.equal(refused.status, 400);
  }
  const otherProvider = await visitor.auth('/api/auth/sign-in/social', { provider: 'github', disableRedirect: true,
    additionalParams: { prompt: 'create' } });
  assert.equal(otherProvider.status, 400);
  const first = await alice.everId('one', 'one@example.test');
  assert.equal(new URL(first.returned.headers.get('location'), publicUrl).pathname, '/projects');
  assert.equal((await alice.read('auth/session')).status, 200);
  const identity = await (await alice.read('auth/session')).json();
  assert.equal(identity.tenant, 'user:' + identity.userId);
  const created = await alice.read('projects', { name: 'Independent workspace', domain: 'example.test' });
  assert.equal(created.status, 201); const project = await created.json();
  assert.equal((await (await alice.read('providers')).json()).find(p => p.id === 'searchapi').configured, false);
  const operatorProviders = await fetch(api + '/v1/providers', { headers: { authorization: 'Bearer ' + operator } });
  assert.equal((await operatorProviders.json()).find(p => p.id === 'searchapi').configured, true);
  await bob.everId('two', 'two@example.test');
  assert.equal((await bob.read('projects/' + project.id)).status, 404);
  const again = client('192.0.2.4'); await again.everId('one', 'one@example.test');
  assert.equal((await again.read('projects/' + project.id)).status, 200);
  const reused = await carol.auth(first.callback);
  assert.equal(carol.session(), undefined); assert.ok(reused.status >= 300);
  const denied = client('192.0.2.5');
  await denied.everId('three', 'three@example.test', { nonce: 'different-test-nonce' });
  assert.equal((await denied.read('projects')).status, 401);

  const sameEmail = client('192.0.2.8');
  await sameEmail.everId('unrelated-subject', 'one@example.test');
  assert.equal((await sameEmail.read('projects/' + project.id)).status, 401);
  const unverified = client('192.0.2.9');
  await unverified.everId('unverified', 'unverified@example.test', { email_verified: false });
  assert.equal((await unverified.read('auth/session')).status, 401);
  const storage = app.get(ResearchDatabase);
  process.env.PINLER_AUTH_WORKSPACE_BINDINGS = JSON.stringify({ [identity.userId]: 'operator' });
  const assigned = new BrowserAuth(storage);
  assert.deepEqual(await assigned.member(alice.session()), { userId: identity.userId, tenant: 'operator' });
  delete process.env.PINLER_AUTH_WORKSPACE_BINDINGS;
  const withdrawn = new BrowserAuth(storage);
  assert.deepEqual(await withdrawn.member(alice.session()), identity);

  const mail = client('192.0.2.6'), address = 'analyst@example.test', password = 'a-fixture-password-strong-enough';
  const signedUp = await mail.auth('/api/auth/sign-up/email', { name: 'Analyst', email: address, password, callbackURL: '/' });
  assert.equal(signedUp.status, 200, await signedUp.clone().text()); assert.ok(!mail.session());
  const verify = mailbox.latestPath('/verify-email');
  assert.equal((await mail.auth('/api/auth/sign-in/email', { email: address, password })).status, 403);
  await mail.auth(verify); assert.equal((await mail.read('auth/session')).status, 200);
  const sessionBeforeLogout = mail.session();
  assert.equal((await mail.auth('/api/auth/sign-out', { disableRedirect: true })).status, 200);
  const previous = await fetch(api + '/v1/projects', { headers: { authorization: 'PinlerSession ' + sessionBeforeLogout } });
  assert.equal(previous.status, 401);
  const signed = await mail.auth('/api/auth/sign-in/email', { email: address, password });
  assert.equal(signed.status, 200); assert.equal((await mail.read('projects/' + project.id)).status, 404);

  assert.equal((await carol.auth('/api/auth/sign-in/magic-link', { email: 'reader@example.test', callbackURL: '/' })).status, 200);
  const link = mailbox.latestPath('/magic-link/verify');
  await carol.auth(link); assert.equal((await carol.read('auth/session')).status, 200);
  const fresh = client('192.0.2.7'); await fresh.auth(link);
  assert.equal((await fresh.read('auth/session')).status, 401);
  assert.equal((await mail.auth('/api/auth/request-password-reset', { email: address, redirectTo: '/reset-password' })).status, 200);
  const reset = await mail.auth(mailbox.latestPath('/reset-password/'));
  const token = new URL(reset.headers.get('location'), publicUrl).searchParams.get('token');
  assert.ok(token); assert.equal((await mail.auth('/api/auth/reset-password', { token, newPassword: password + '-new' })).status, 200);
  assert.equal((await mail.read('auth/session')).status, 401);
  assert.equal((await mail.auth('/api/auth/sign-in/email', { email: address, password: password + '-new' })).status, 200);
});
