import assert from 'node:assert/strict';
import { randomBytes, createHash } from 'node:crypto';
import { test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';
import { registerProvider } from '@ever-pinler/providers';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { CredentialVault } from '../dist/credential-vault.js';
import { providerConnections } from '../dist/schema.js';

test('tenant credential custody, activation, PKCE grants and authorized property selection', { timeout: 120000 }, async t => {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  const accountKey = randomBytes(32).toString('base64url');
  const acquiredAccessToken = randomBytes(32).toString('base64url');
  const acquiredRefreshToken = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_GOOGLE_OAUTH_CLIENT_ID = 'service-client.example';
  process.env.PINLER_GOOGLE_OAUTH_CLIENT_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_GOOGLE_REDIRECT_URI = 'http://localhost:4300/oauth/google/callback';
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  let collected = 0;
  registerProvider({ id: 'tenant-connector', name: 'Tenant connector', version: 1,
    operations: { sample: { description: 'Read from a configured connection', fields: [] } },
    credentialFields: [{ name: 'apiKey', label: 'API key', secret: true }, { name: 'model', label: 'Model', secret: false }],
    configured: ({ credentials }) => !!credentials?.apiKey, async run(_cap, _input, ctx) {
      assert.equal(ctx.tenantId, 'alpha'); assert.ok(ctx.credentials.apiKey === accountKey); collected++;
      return { observations: [], recommendations: [] };
    } });
  const native = globalThis.fetch;
  let challenge;
  let exchanged = 0;
  let refreshed = 0;
  globalThis.fetch = async (url, init) => {
    const destination = new URL(url);
    if (destination.hostname === '127.0.0.1') return native(url, init);
    const respond = body => Response.json(body);
    if (destination.href === 'https://oauth2.googleapis.com/token') {
      const params = init.body;
      assert.ok(params.get('client_secret') === process.env.PINLER_GOOGLE_OAUTH_CLIENT_SECRET);
      if (params.get('grant_type') === 'authorization_code') {
        assert.ok(createHash('sha256').update(params.get('code_verifier')).digest('base64url') === challenge);
        exchanged++; return respond({ access_token: acquiredAccessToken, refresh_token: acquiredRefreshToken });
      }
      assert.ok(params.get('refresh_token') === acquiredRefreshToken);
      refreshed++; return respond({ access_token: acquiredAccessToken });
    }
    assert.ok(init.headers.authorization === 'Bearer ' + acquiredAccessToken);
    if (destination.href === 'https://www.googleapis.com/webmasters/v3/sites') {
      return respond({ siteEntry: [{ siteUrl: 'sc-domain:example.com', permissionLevel: 'siteOwner' },
        { siteUrl: 'sc-domain:other.com', permissionLevel: 'siteUnverifiedUser' }] });
    }
    if (destination.hostname === 'analyticsadmin.googleapis.com') {
      const final = destination.searchParams.has('pageToken');
      return respond({ accountSummaries: [{ propertySummaries: [{ property: 'properties/' + (final ? '43' : '42'),
        displayName: final ? 'Second' : 'First' }] }], nextPageToken: final ? '' : 'next-page' });
    }
    throw new Error('Unexpected outbound host in connector test');
  };
  t.after(() => { globalThis.fetch = native; });
  const app = await createApp();
  t.after(async () => app.close());
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, body, token = alpha) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body) });
    return { status: response.status, body: await response.json() };
  }

  const base = '/providers/tenant-connector/settings';
  const save = await request('PATCH', base, { credentials: { apiKey: accountKey } });
  assert.equal(save.status, 200);
  assert.ok(save.body.configured && save.body.enabled);
  assert.ok(!JSON.stringify(save.body).includes(accountKey));
  assert.deepEqual(save.body.storedKeys, ['apiKey']);
  assert.equal((await request('PATCH', base, { credentials: { unknownField: 'value' } })).status, 400);
  const edit = await request('PATCH', base, { credentials: { model: 'research-v1' } });
  assert.deepEqual(edit.body.values, { model: 'research-v1' });
  assert.deepEqual(edit.body.storedKeys, ['apiKey','model']);
  assert.equal((await request('GET', base, undefined, beta)).body.configured, false);
  const [row] = await app.get(ResearchDatabase).db.select().from(providerConnections);
  assert.ok(row.sealedCredentials.startsWith('v1.') && !row.sealedCredentials.includes(accountKey));
  assert.throws(() => app.get(CredentialVault).open(row.sealedCredentials, 'beta', 'tenant-connector', 'credentials'));
  assert.throws(() => app.get(CredentialVault).open(row.sealedCredentials, 'alpha', 'other-provider', 'credentials'));
  const project = (await request('POST', '/projects', { name: 'Tenant settings', domain: 'example.com' })).body;
  const job = { providerId: 'tenant-connector', capability: 'sample', input: {} };
  const runs = '/projects/' + project.id + '/runs';
  const run = await request('POST', runs, job);
  assert.equal(run.status, 202);
  for (let i = 0; i < 100; i++) {
    const r = await request('GET', runs + '/' + run.body.id);
    if (r.body.status === 'completed') break;
    if (i === 99) assert.fail('Connector did not complete.');
    await sleep(100);
  }
  assert.equal(collected, 1);
  assert.equal((await request('PATCH', base, { enabled: false })).body.enabled, false);
  assert.equal((await request('POST', runs, job)).status, 503);
  assert.equal((await request('DELETE', base)).body.storedKeys.length, 0);
  assert.equal((await request('PATCH', base, { enabled: true })).body.configured, false);

  const source = '/providers/search-console';
  let start = await request('POST', source + '/oauth/start', {});
  assert.equal(start.status, 200);
  let url = new URL(start.body.authorizationUrl);
  assert.equal(url.origin, 'https://accounts.google.com');
  assert.equal(url.searchParams.get('code_challenge_method'), 'S256');
  assert.equal(url.searchParams.get('scope'), 'https://www.googleapis.com/auth/webmasters.readonly');
  let state = url.searchParams.get('state');
  challenge = url.searchParams.get('code_challenge');
  const code = randomBytes(32).toString('base64url');
  assert.equal((await request('POST', source + '/oauth/complete', { state, code }, beta)).status, 400);
  assert.equal(exchanged, 0);
  const completed = await request('POST', source + '/oauth/complete', { state, code });
  assert.equal(completed.status, 200);
  assert.ok(!JSON.stringify(completed.body).includes(acquiredRefreshToken));
  assert.equal(completed.body.configured, false);
  assert.equal((await request('POST', source + '/oauth/complete', { state, code })).status, 400);
  assert.equal(exchanged, 1);
  assert.deepEqual((await request('GET', source + '/properties')).body, [{ id: 'sc-domain:example.com', label: 'sc-domain:example.com' }]);
  assert.equal(refreshed, 1);
  assert.equal((await request('PATCH', source + '/settings', { credentials: { domain: 'example.com', siteUrl: 'sc-domain:other.com' } })).status, 400);
  assert.equal((await request('PATCH', source + '/settings', { credentials: { domain: 'shop.example.com', siteUrl: 'https://example.com/' } })).status, 400);
  assert.equal((await request('PATCH', source + '/settings', { credentials: { domain: 'example.com', siteUrl: 'sc-domain:example.com' } })).body.configured, true);
  assert.equal((await request('GET', source + '/properties', undefined, beta)).status, 503);
  start = await request('POST', source + '/oauth/start', {});
  state = new URL(start.body.authorizationUrl).searchParams.get('state');
  await request('DELETE', source + '/settings');
  assert.equal((await request('POST', source + '/oauth/complete', { state, code })).status, 400);
  assert.equal((await request('GET', source + '/properties')).status, 409);
  await request('PATCH', '/providers/google-analytics/settings', { credentials: { accessToken: acquiredAccessToken } });
  assert.deepEqual((await request('GET', '/providers/google-analytics/properties')).body,
    [{ id: '42', label: 'First' }, { id: '43', label: 'Second' }]);
});
