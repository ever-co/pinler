// Loaded only by the integrated browser test's Nest process. All Google traffic terminates here.
import assert from 'node:assert/strict';
import { createHash, randomUUID } from 'node:crypto';

const nativeFetch = globalThis.fetch;
const refreshGrants = new Map();
const accessGrants = new Map();
const host = 'shop.example.test';
const scopes = { ga4: 'analytics.readonly', gsc: 'webmasters.readonly' };
const hosts = new Set(['oauth2.googleapis.com', 'www.googleapis.com', 'analyticsadmin.googleapis.com', 'analyticsdata.googleapis.com']);
const json = (body, status = 200) => Response.json(body, { status });

function exchange(params) {
  assert.equal(params.get('client_id'), 'local-google-client');
  assert.equal(params.get('client_secret'), 'local-google-secret');
  if (params.get('grant_type') === 'authorization_code') {
    const [source, mode, challenge] = (params.get('code') || '').split('.');
    assert.ok(Object.hasOwn(scopes, source));
    assert.equal(params.get('redirect_uri'), 'http://localhost:14311/oauth/google/callback');
    assert.equal(createHash('sha256').update(params.get('code_verifier')).digest('base64url'), challenge);
    const id = randomUUID();
    refreshGrants.set(id, { source, revoked: false, transientInventoryFailure: source === 'ga4' });
    const scope = 'https://www.googleapis.com/auth/' + (mode === 'wrong-scope' ? 'openid' : scopes[source]);
    // Requests for inventory and reporting must use a freshly exchanged token.
    return json({ refresh_token: id, scope });
  }
  assert.equal(params.get('grant_type'), 'refresh_token');
  const grant = refreshGrants.get(params.get('refresh_token'));
  if (!grant || grant.revoked) return json({ error: 'invalid_grant' }, 400);
  const access = randomUUID();
  accessGrants.set(access, grant);
  return json({ access_token: access });
}

globalThis.fetch = async (input, init = {}) => {
  const url = new URL(input instanceof Request ? input.url : input);
  if (!hosts.has(url.hostname)) {
    assert.ok(!url.hostname.endsWith('.googleapis.com') && !url.hostname.endsWith('.google.com'));
    return nativeFetch(input, init);
  }
  if (url.href === 'https://oauth2.googleapis.com/token') return exchange(init.body);
  const grant = accessGrants.get(new Headers(init.headers).get('authorization')?.slice(7));
  assert.ok(grant && !grant.revoked);
  if (url.href === 'https://www.googleapis.com/webmasters/v3/sites') {
    assert.equal(grant.source, 'gsc');
    accessGrants.delete(new Headers(init.headers).get('authorization').slice(7));
    return json({ siteEntry: [
      { siteUrl: 'sc-domain:example.test', permissionLevel: 'siteRestrictedUser' },
      { siteUrl: 'https://unverified.example.test/', permissionLevel: 'siteUnverifiedUser' },
      { siteUrl: 'https://unknown.example.test/' },
    ] });
  }
  if (url.hostname === 'analyticsadmin.googleapis.com') {
    assert.equal(grant.source, 'ga4');
    assert.equal(url.pathname, '/v1beta/accountSummaries');
    assert.equal(url.searchParams.get('pageSize'), '200');
    if (grant.transientInventoryFailure) {
      grant.transientInventoryFailure = false;
      return json({}, 503);
    }
    const next = url.searchParams.get('pageToken');
    assert.ok(next === null || next === 'second');
    const propertySummaries = [{ property: 'properties/101', displayName: 'First property' }];
    if (next) {
      propertySummaries.push({ property: 'properties/202', displayName: 'Second property' });
      accessGrants.delete(new Headers(init.headers).get('authorization').slice(7));
    }
    return json({ accountSummaries: [{ propertySummaries }], ...(next ? {} : { nextPageToken: 'second' }) });
  }
  const body = JSON.parse(init.body);
  const analytics = grant.source === 'ga4';
  let offset;
  if (analytics) {
    assert.equal(url.href, 'https://analyticsdata.googleapis.com/v1beta/properties/202:runReport');
    assert.equal(body.limit, '500');
    assert.equal(body.dimensionFilter.filter.fieldName, 'hostName');
    const { value, matchType, caseSensitive } = body.dimensionFilter.filter.stringFilter;
    assert.equal(matchType, 'FULL_REGEXP');
    const filter = new RegExp('^(?:' + value + ')$', caseSensitive ? '' : 'i');
    assert.ok(filter.test(host) && filter.test('sub.' + host) && !filter.test('other.example.test'));
    offset = Number(body.offset);
  } else {
    assert.equal(decodeURIComponent(url.pathname), '/webmasters/v3/sites/sc-domain:example.test/searchAnalytics/query');
    assert.equal(body.rowLimit, 500);
    const { dimension, operator, expression } = body.dimensionFilterGroups[0].filters[0];
    assert.equal(dimension, 'page');
    assert.equal(operator, 'includingRegex');
    const filter = new RegExp(expression.replace(/^\(\?i\)/, ''), 'i');
    assert.ok(filter.test('https://' + host + '/a') && filter.test('https://sub.' + host + ':8443/a'));
    assert.ok(!filter.test('https://' + host + '.outside.test/a') && !filter.test('https://other.example.test/a'));
    offset = body.startRow;
  }
  assert.ok(offset === 0 || offset === 500);
  const rows = Array.from({ length: offset ? 1 : 500 }, (_, i) => {
    const n = offset + i + 1;
    return analytics
      ? { dimensionValues: [{ value: '/path-' + n }], metricValues: [{ value: '3' }, { value: '2' }] }
      : { keys: ['question-' + n, 'https://' + host + '/path-' + n], clicks: 2, impressions: 9 };
  });
  if (offset && !analytics) {
    // A malformed supplier response must never write a sibling project's URL into evidence.
    rows.push({ keys: ['outside-project', 'https://other.example.test/private'], clicks: 1, impressions: 2 });
    grant.revoked = true;
  }
  return json({ rows, ...(analytics ? { rowCount: 501 } : {}) });
};
