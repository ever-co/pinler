import { test } from 'node:test';
import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { eq } from 'drizzle-orm';
import { testIssuer } from './fixtures/account-identity.mjs';
import { socialIdentities } from './fixtures/social-identities.mjs';

test('a verified account connects and disconnects providers with exclusive ownership and one usable method', { timeout: 60000 }, async t => {
  const issuer = await testIssuer(), social = socialIdentities(t);
  t.after(() => issuer.close());
  const { createApp } = await import('../dist/app.js');
  const { ResearchDatabase } = await import('../dist/database.js');
  const { authSession } = await import('../dist/auth-schema.js');
  const publicUrl = 'http://localhost:14382', operator = randomUUID();
  const native = process.env.PINLER_ACCOUNT_TEST_DATABASE_URL;
  delete process.env.DATABASE_URL; delete process.env.PINLER_DB_DRIVER;
  if (native) {
    const uri = new URL(native);
    assert.equal(uri.hostname, '127.0.0.1'); assert.equal(uri.pathname, '/pinler_identity_test');
    process.env.DATABASE_URL = native;
  }
  Object.assign(process.env, { NODE_ENV: 'test', PINLER_DATA_DIR: 'memory://', PINLER_API_KEYS: JSON.stringify({ operator }),
    PINLER_AUTH_URL: publicUrl, PINLER_AUTH_SECRET: randomBytes(40).toString('hex'),
    PINLER_AUTH_RELAY_SECRET: randomBytes(40).toString('hex'), PINLER_AUTH_MAGIC_LINK: 'false', PINLER_AUTH_EMAIL_PASSWORD: 'false',
    PINLER_EVER_ID_ISSUER: issuer.origin, PINLER_EVER_ID_CLIENT_ID: 'pinler', PINLER_EVER_ID_CLIENT_SECRET: 'fixture-client-secret' });
  for (const provider of ['facebook', 'google', 'github', 'linkedin']) {
    process.env['PINLER_AUTH_' + provider.toUpperCase() + '_CLIENT_ID'] = 'fixture-' + provider;
    process.env['PINLER_AUTH_' + provider.toUpperCase() + '_CLIENT_SECRET'] = 'local-test-secret';
  }
  const app = await createApp(); await app.listen(0, '127.0.0.1');
  t.after(() => app.close());
  const api = await app.getUrl(), storage = app.get(ResearchDatabase);
  let clientNumber = 0;
  function browser() {
    const cookies = new Map(), ip = '192.0.2.' + (++clientNumber);
    async function auth(path, body) {
      const resp = await fetch(api + path, { method: body === undefined ? 'GET' : 'POST', redirect: 'manual',
        headers: { origin: publicUrl, 'content-type': 'application/json', 'x-pinler-client-ip': ip,
          'x-pinler-auth-relay': process.env.PINLER_AUTH_RELAY_SECRET,
          cookie: [...cookies].map(([k, v]) => k + '=' + v).join('; ') }, body: body === undefined ? undefined : JSON.stringify(body) });
      for (const v of resp.headers.getSetCookie()) {
        const pair = v.split(';')[0], pos = pair.indexOf('=');
        cookies.set(pair.slice(0, pos), pair.slice(pos + 1));
      }
      return resp;
    }
    async function begin(action, provider, id, email, verified = true) {
      const resp = await auth('/api/auth/' + action, { provider, callbackURL: '/account/sign-in',
        errorCallbackURL: '/account/sign-in?error=link', disableRedirect: true });
      assert.equal(resp.status, 200, await resp.clone().text());
      const { url } = await resp.json();
      return provider === 'ever-id' ? issuer.authorize(url, publicUrl, id, email, { email_verified: verified })
        : social.authorize(url, publicUrl, provider, id, email, verified);
    }
    async function attempt(action, provider, id, email, verified) {
      const response = await auth(await begin(action, provider, id, email, verified));
      assert.ok([302,303].includes(response.status));
      return new URL(response.headers.get('location'), publicUrl);
    }
    const data = (path, body) => fetch(api + '/v1/' + path, { headers: { 'content-type': 'application/json',
      authorization: 'PinlerSession ' + cookies.get('pinler-id.session_token') }, method: body ? 'POST' : 'GET',
      body: body && JSON.stringify(body) });
    const list = async () => {
      const response = await auth('/api/auth/list-accounts'); assert.equal(response.status, 200);
      const rows = await response.json();
      rows.forEach(row => assert.deepEqual(Object.keys(row).sort(), ['canDisconnect', 'id', 'providerId']));
      return rows;
    };
    return { auth, begin, attempt, data, list };
  }
  const alice = browser(), bob = browser(), suffix = randomUUID();
  const email = suffix + '@example.test', otherEmail = 'other-' + email;
  await alice.attempt('sign-in/social', 'ever-id', 'alice-' + suffix, email);
  const created = await alice.data('projects', { name: 'Connected identity research', domain: 'example.test' });
  assert.equal(created.status, 201); const { id: project } = await created.json();
  const [ever] = await alice.list(); assert.equal(ever.canDisconnect, false);
  const disconnect = (client, id) => client.auth('/api/auth/unlink-account', { accountId: id });
  assert.equal((await disconnect(alice, ever.id)).status, 409);
  const anon = await fetch(api + '/api/auth/list-accounts', { headers: { authorization: 'Bearer ' + operator } });
  assert.equal(anon.status, 401);
  await bob.attempt('sign-in/social', 'ever-id', 'bob-' + suffix, otherEmail);
  assert.equal((await disconnect(bob, ever.id)).status, 404);
  const noFacebookSignup = browser();
  await noFacebookSignup.attempt('sign-in/social', 'facebook', '100', 'fresh-' + email);
  assert.equal((await noFacebookSignup.data('auth/session')).status, 401);
  for (const [provider, id] of Object.entries({ google: 'first-' + suffix, github: '90001', linkedin: 'first-' + suffix })) {
    const first = browser(), address = provider + '-first-' + email;
    await first.attempt('sign-in/social', provider, id, address, false);
    assert.equal((await first.data('auth/session')).status, 401, provider);
    await first.attempt('sign-in/social', provider, id, address, true);
    assert.equal((await first.data('auth/session')).status, 200, provider);
    assert.equal((await first.data('projects/' + project)).status, 404, provider);
  }
  const results = {};
  for (const [provider, id] of Object.entries({ google: 'g-' + suffix, github: '111010', linkedin: 'l-' + suffix, facebook: '100011' })) {
    const unlinked = browser();
    await unlinked.attempt('sign-in/social', provider, id, email);
    assert.equal((await unlinked.data('projects/' + project)).status, 401, provider);
    const destination = await alice.attempt('link-social', provider, id, email);
    assert.equal(destination.pathname + destination.search, '/account/sign-in', provider + ' ' + destination.search);
    const signed = browser();
    await signed.attempt('sign-in/social', provider, id, email);
    assert.equal((await signed.data('projects/' + project)).status, 200, provider);
    results[provider] = (await signed.list()).find(row => row.providerId === provider);
    assert.equal(results[provider].canDisconnect, true);
  }
  const foreign = await bob.attempt('link-social', 'google', 'g-' + suffix, otherEmail);
  assert.ok(foreign.searchParams.has('error')); assert.equal((await bob.list()).length, 1);
  const mismatch = await bob.attempt('link-social', 'linkedin', 'distinct-' + suffix, email);
  assert.ok(mismatch.searchParams.has('error')); assert.equal((await bob.list()).length, 1);
  const pending = await bob.begin('link-social', 'facebook', '999999', otherEmail);
  await bob.auth('/api/auth/sign-out', { disableRedirect: true }); await bob.auth(pending);
  const returnBob = browser(); await returnBob.attempt('sign-in/social', 'ever-id', 'bob-' + suffix, otherEmail);
  assert.equal((await returnBob.list()).length, 1);
  assert.equal((await returnBob.data('projects/' + project)).status, 404);
  for (const provider of ['google', 'github', 'linkedin']) assert.equal((await disconnect(alice, results[provider].id)).status, 200);
  const disconnected = browser(); await disconnected.attempt('sign-in/social', 'github', '111010', email);
  assert.equal((await disconnected.data('auth/session')).status, 401);
  const pair = await alice.list(); assert.equal(pair.length, 2);
  const { userId } = await (await alice.data('auth/session')).json();
  const { BrowserAuth } = await import('../dist/browser-auth.js');
  const facebookClient = process.env.PINLER_AUTH_FACEBOOK_CLIENT_ID;
  delete process.env.PINLER_AUTH_FACEBOOK_CLIENT_ID;
  const withoutFacebook = new BrowserAuth(storage);
  process.env.PINLER_AUTH_FACEBOOK_CLIENT_ID = facebookClient;
  const configuredRows = await withoutFacebook.listAccounts(userId);
  assert.equal(configuredRows.find(row => row.providerId === 'ever-id').canDisconnect, false);
  assert.equal(configuredRows.find(row => row.providerId === 'facebook').canDisconnect, true);
  await assert.rejects(withoutFacebook.unlinkAccount(userId, ever.id), err => err.getStatus() === 409);
  const race = await Promise.all(pair.map(row => disconnect(alice, row.id)));
  assert.deepEqual(race.map(r => r.status).sort(), [200, 409]);
  const [last] = await alice.list(); assert.equal(last.canDisconnect, false);
  await storage.db.update(authSession).set({ createdAt: new Date(Date.now() - 16 * 60 * 1000) }).where(eq(authSession.userId, userId));
  for (const [path, body] of [['link-social', { provider: 'github' }], ['unlink-account', { accountId: last.id }]]) {
    const denied = await alice.auth('/api/auth/' + path, body);
    assert.equal(denied.status, 403); assert.equal((await denied.json()).code, 'SESSION_NOT_FRESH');
  }
  assert.equal((await alice.list()).length, 1);
  for (const key of ['https://graph.facebook.com/debug_token', 'https://www.googleapis.com/oauth2/v3/certs',
    'https://api.github.com/user/emails', 'https://api.linkedin.com/v2/userinfo']) assert.ok(social.requests.has(key), key);
});
