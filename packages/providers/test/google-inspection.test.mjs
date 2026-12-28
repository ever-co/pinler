import assert from 'node:assert/strict';
import { test } from 'node:test';
import { InspectionError, inspectUrl, propertyCoversUrl, searchConsoleProperty, urlInspectionEndpoint } from '../dist/index.js';

const refreshing = { domain: 'slotwise.example.com', siteUrl: 'sc-domain:slotwise.example.com', refreshToken: 'refresh-1',
  clientId: 'client-1', clientSecret: 'secret-1' };
const address = 'https://www.slotwise.example.com/blog/salon-no-shows';

// Answers the token exchange and the inspection the way Google does, and records what was asked.
function google(t, inspect, grant = () => Response.json({ access_token: 'access-1' })) {
  const native = globalThis.fetch;
  const calls = [];
  globalThis.fetch = async (url, init) => {
    const href = String(url);
    calls.push({ href, init });
    if (href === 'https://oauth2.googleapis.com/token') return grant(init.body);
    assert.equal(href, urlInspectionEndpoint);
    return inspect(JSON.parse(init.body), new Headers(init.headers));
  };
  t.after(() => { globalThis.fetch = native; });
  return calls;
}

function rejectsWith(promise, message, retry) {
  return assert.rejects(promise, (error) => {
    assert.ok(error instanceof InspectionError);
    assert.match(error.message, message);
    assert.equal(error.retry, retry);
    return true;
  });
}

test('an indexed address comes back with its coverage, last crawl and report link', async t => {
  const calls = google(t, (body, headers) => {
    assert.deepEqual(body, { inspectionUrl: address, siteUrl: 'sc-domain:slotwise.example.com' });
    assert.equal(headers.get('authorization'), 'Bearer access-1');
    return Response.json({ inspectionResult: {
      inspectionResultLink: 'https://search.google.com/search-console/inspect?resource_id=x',
      indexStatusResult: { verdict: 'PASS', coverageState: 'Submitted and indexed', lastCrawlTime: '2026-12-07T08:15:00Z' },
    } });
  }, (params) => {
    assert.equal(params.get('grant_type'), 'refresh_token');
    assert.equal(params.get('refresh_token'), 'refresh-1');
    return Response.json({ access_token: 'access-1' });
  });
  const result = await inspectUrl(refreshing, address);
  assert.deepEqual(result, { indexed: true, verdict: 'PASS', coverage: 'Submitted and indexed',
    lastCrawlAt: '2026-12-07T08:15:00.000Z', link: 'https://search.google.com/search-console/inspect?resource_id=x' });
  assert.equal(calls.length, 2);
});

test('an address Google has not indexed yet says so, and a report link elsewhere is dropped', async t => {
  google(t, () => Response.json({ inspectionResult: {
    inspectionResultLink: 'https://elsewhere.example/inspect',
    indexStatusResult: { verdict: 'NEUTRAL', coverageState: 'Discovered - currently not indexed', lastCrawlTime: 'never' },
  } }));
  const result = await inspectUrl({ ...refreshing, refreshToken: undefined, accessToken: 'access-1' }, address);
  assert.deepEqual(result, { indexed: false, verdict: 'NEUTRAL', coverage: 'Discovered - currently not indexed',
    lastCrawlAt: null, link: null });
});

test('an address outside the property, or no usable sign-in, is refused before any call', async t => {
  const calls = google(t, () => assert.fail('nothing should be inspected'));
  await rejectsWith(inspectUrl(refreshing, 'https://other.example.com/blog/a'), /does not cover/, false);
  const prefix = { ...refreshing, siteUrl: 'https://www.slotwise.example.com/blog/' };
  await rejectsWith(inspectUrl(prefix, 'https://www.slotwise.example.com/shop/a'), /does not cover/, false);
  await rejectsWith(inspectUrl({ domain: 'slotwise.example.com', siteUrl: refreshing.siteUrl }, address),
    /Connect Search Console/, false);
  await rejectsWith(inspectUrl({ domain: 'slotwise.example.com' }, address), /Connect Search Console/, false);
  assert.equal(calls.length, 0);
});

test('a refused sign-in stops, while an outage or a spent quota can be tried again', async t => {
  let status = 400;
  google(t, () => new Response('{}', { status }), () => new Response('{"error":"invalid_grant"}', { status }));
  await rejectsWith(inspectUrl(refreshing, address), /refused the saved Search Console sign-in/, false);
  status = 503;
  await rejectsWith(inspectUrl(refreshing, address), /could not be reached to renew/, true);
});

test('each refusal of the inspection says whether asking again later can help', async t => {
  let status;
  google(t, () => new Response('{}', { status }));
  const outcomes = [[401, /refused the saved Search Console sign-in/, false], [403, /cannot read sc-domain/, false],
    [400, /did not accept this address/, false], [429, /inspection limit/, true], [500, /answered 500/, true]];
  for (const [code, message, retry] of outcomes) {
    status = code;
    await rejectsWith(inspectUrl(refreshing, address), message, retry);
  }
});

test('a domain property covers its subdomains, a URL prefix only the addresses under it', () => {
  const domain = searchConsoleProperty('sc-domain:slotwise.example.com');
  assert.equal(propertyCoversUrl(domain, new URL(address)), true);
  assert.equal(propertyCoversUrl(domain, new URL('https://slotwise.example.com.evil.example/a')), false);
  const prefix = searchConsoleProperty('https://www.slotwise.example.com/blog/');
  assert.equal(propertyCoversUrl(prefix, new URL(address)), true);
  assert.equal(propertyCoversUrl(prefix, new URL('http://www.slotwise.example.com/blog/a')), false);
});
