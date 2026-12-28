// SPDX-License-Identifier: Apache-2.0
// Drives the old Google authorization service and the two Google providers through the supplier fixture of the old
// browser test (`apps/api/test/fixtures/google-transport.mjs`), in the order of
// `apps/web/tests/integrated/google-properties.spec.ts`: a consent with the wrong scope, two good consents, the
// property lists (the first analytics list fails once), the two reports, and the revoked grant. The saved
// connections live in memory here; what they return is never recorded as an old answer. Run under `record-hooks.mjs`.
import test from 'node:test';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const old = (path) => import(pathToFileURL(join(process.env.G22_OLD_CODE, path)).href);
Object.assign(process.env, {
  PINLER_GOOGLE_OAUTH_CLIENT_ID: 'local-google-client',
  PINLER_GOOGLE_OAUTH_CLIENT_SECRET: 'local-google-secret',
  PINLER_GOOGLE_REDIRECT_URI: 'http://localhost:14311/oauth/google/callback',
});
await old('apps/api/test/fixtures/google-transport.mjs');
const { runProvider } = await old('packages/providers/dist/index.js');
const { GoogleOAuthService } = await old('apps/api/dist/google-oauth.service.js');

const tenant = 'g22-tenant';
const domain = 'shop.example.test';
const states = new Map();
const grants = new Map();
const connections = {
  async reserveState(_tenant, _id, hashed, verifier, redirectUri, clientId) {
    states.set(hashed, { verifier, redirectUri, clientId });
    return '2026-12-10T09:10:00.000Z';
  },
  async consumeState(_tenant, _id, hashed) {
    const proof = states.get(hashed);
    states.delete(hashed);
    return proof;
  },
  async finishState(_tenant, id, _hashed, grant) {
    grants.set(id, grant);
  },
  async propertyCredentials(_tenant, id) {
    return grants.get(id) ?? {};
  },
};
const service = new GoogleOAuthService(connections);

// The fake consent page of the browser test: the code carries the source, the mode and the challenge.
async function consent(id, mode) {
  const { authorizationUrl } = await service.start(tenant, id);
  const params = new URL(authorizationUrl).searchParams;
  const source = id === 'google-analytics' ? 'ga4' : 'gsc';
  const code = [source, mode, params.get('code_challenge')].join('.');
  await service.complete(tenant, id, { state: params.get('state'), code }).catch(() => undefined);
}

const week = { startDate: '2026-01-01', endDate: '2026-01-07' };
const credentialsOf = (id, chosen) => ({ domain, ...grants.get(id), ...chosen });

test('a consent that grants the wrong scope is refused', async () => {
  await consent('google-analytics', 'wrong-scope');
});

test('analytics: consent, a property list that fails once, then two pages of properties', async () => {
  await consent('google-analytics', 'ok');
  await service.properties(tenant, 'google-analytics').catch(() => undefined);
  await service.properties(tenant, 'google-analytics');
});

test('search console: consent and the readable sites', async () => {
  await consent('search-console', 'ok');
  await service.properties(tenant, 'search-console');
});

test('analytics traffic of the chosen property, twice', async () => {
  const context = { domain, credentials: credentialsOf('google-analytics', { propertyId: '202' }) };
  await runProvider('google-analytics', 'traffic', week, context);
  await runProvider('google-analytics', 'traffic', week, context);
});

test('search performance of the chosen site, whose grant is revoked after the second page', async () => {
  const context = { domain, credentials: credentialsOf('search-console', { siteUrl: 'sc-domain:example.test' }) };
  await runProvider('search-console', 'performance', week, context);
  await runProvider('search-console', 'performance', week, context).catch(() => undefined);
  await service.properties(tenant, 'search-console').catch(() => undefined);
});
