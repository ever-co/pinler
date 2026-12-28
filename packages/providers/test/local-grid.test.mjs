import { test } from 'node:test';
import assert from 'node:assert/strict';
import { describeProvider, planMetering, runProvider } from '../dist/index.js';

const ctx = { domain: 'example.org', market: 'ES', language: 'es', credentials: { apiKey: 'fixture-only' } };
const input = { keyword: 'bike repairs', placeId: 'place-target', latitude: 39.46, longitude: -0.37, gridSize: '1x1' };
const success = local_results => ({ search_metadata: { id: 'sample-map', status: 'Success' }, local_results });
const listing = { place_id: 'place-target', position: 7, title: 'Repairs', data_id: 'data-target',
  website: 'https://example.org/repairs', gps_coordinates: { latitude: 39.4, longitude: -0.31 } };
function fixture(t, payloads) {
  const calls = [];
  t.mock.method(globalThis, 'fetch', async (target, init) => {
    const url = new URL(target);
    calls.push({ url, init });
    const response = payloads[calls.length - 1];
    if (response instanceof Error) throw response;
    return Response.json(response);
  });
  return calls;
}
const collect = (override = {}, project = ctx) => runProvider('searchapi', 'local-grid', { ...input, ...override }, project);

test('a bounded local call plan validates before any supplier request', t => {
  const calls = fixture(t, []);
  assert.equal(describeProvider('searchapi', ctx).operations['local-grid'].metering, 'per-call');
  assert.deepEqual(planMetering('searchapi', 'local-grid', input), { meteredRuns: 1, plannedCalls: 1, units: 1 });
  assert.deepEqual(planMetering('searchapi', 'local-grid', { ...input, gridSize: '3x3' }),
    { meteredRuns: 1, plannedCalls: 9, units: 9 });
  assert.deepEqual(planMetering('searchapi', 'rank', {}), { meteredRuns: 1, plannedCalls: null, units: 1 });
  for (const invalid of [{ gridSize: undefined }, { gridSize: '5x5' }, { latitude: 85 }, { longitude: 181 },
    { latitude: '' }, { placeId: ' ' }, { placeId: 'two ids' }, { spacingMeters: 99 }, { zoom: 15.5 }]) {
    assert.throws(() => planMetering('searchapi', 'local-grid', { ...input, ...invalid }), /local grid inputs/);
  }
  assert.equal(calls.length, 0);
});

test('grid center, map zoom, credentials and listing identity stay distinct', async t => {
  const calls = fixture(t, [success([{ ...listing, place_id: 'different', position: 1 }, listing])]);
  const result = await collect({ zoom: 17 });
  const [summary, point] = result.observations;
  assert.equal(calls.length, 1);
  const { url, init } = calls[0];
  assert.equal(url.origin + url.pathname, 'https://www.searchapi.io/api/v1/search');
  assert.deepEqual(Object.fromEntries(url.searchParams), { engine: 'google_maps', q: input.keyword, hl: 'es', page: '1',
    ll: '@39.46,-0.37,17z', gl: 'es' });
  assert.equal(new Headers(init.headers).get('Authorization'), 'Bearer fixture-only');
  assert.equal(summary.value, 'complete');
  assert.equal(point.value, 7);
  assert.equal(point.details.supplierSearchId, 'sample-map');
  assert.equal(point.details.returnedListings, 2);
  assert.equal(point.details.latitude, input.latitude);
  assert.deepEqual(point.details.listing, { placeId: input.placeId, dataId: 'data-target',
    title: 'Repairs', coordinates: listing.gps_coordinates });
  assert.equal(point.url, listing.website);
  assert.equal(result.cost, undefined);
});

test('all nine points are unique across the antimeridian and preserve gaps in first-page evidence', async t => {
  const calls = fixture(t, [
    success([listing]), success([]), success([{ ...listing, place_id: 'namesake' }]),
    success(undefined), success([{ title: 'Unidentified' }]), success([{ ...listing, position: undefined }]),
    success([null]), success([{ ...listing, position: 0 }]), success([listing]),
  ]);
  const result = await collect({ gridSize: '3x3', longitude: 179.999, spacingMeters: 500 }, { ...ctx, market: 'Valencia' });
  const [summary, ...points] = result.observations;
  assert.equal(calls.length, 9);
  assert.equal(calls.some(({ url }) => url.searchParams.has('gl')), false);
  assert.equal(new Set(calls.map(({ url }) => url.searchParams.get('ll'))).size, 9);
  assert.ok(points[0].details.latitude > input.latitude);
  assert.ok(points[0].details.longitude < 179.999);
  assert.ok(points[2].details.longitude < -179);
  assert.ok(points[8].details.latitude < input.latitude);
  assert.equal(points[4].details.latitude, input.latitude);
  assert.equal(points[4].details.longitude, 179.999);
  assert.deepEqual(points.map(p => p.details.state), ['ranked', 'absent on returned page', 'absent on returned page',
    'unknown', 'unknown', 'matched without position', 'unknown', 'matched without position', 'ranked']);
  assert.equal(summary.value, 'partial');
  assert.equal(summary.details.resolvedPoints, 4);
  assert.equal(summary.details.matchedPoints, 4);
  assert.equal(summary.details.unknownPositions, 5);
  assert.equal(summary.details.unattemptedPoints, 0);
});

test('a failed call preserves earlier observations, distinguishes remaining points and never retries', async t => {
  const calls = fixture(t, [success([]), new Error('private-fixture')]);
  const [summary, ...points] = (await collect({ gridSize: '3x3' })).observations;
  assert.equal(calls.length, 2);
  assert.equal(summary.details.attemptedCalls, 2);
  assert.equal(summary.details.unattemptedPoints, 7);
  assert.equal(summary.value, 'partial');
  assert.equal(points[0].details.state, 'absent on returned page');
  assert.equal(points[1].details.state, 'unknown');
  assert.ok(points.slice(2).every(point => point.details.state === 'not attempted' && point.value === null));
  assert.equal(JSON.stringify(points).includes('private-fixture'), false);
});

test('supplier failure with a result-shaped payload cannot establish a rank or charge', async t => {
  fixture(t, [{ ...success([listing]), error: 'supplier fixture failure' }]);
  const [summary, point] = (await collect()).observations;
  assert.equal(summary.value, 'unavailable');
  assert.equal(point.details.supplierSearchId, 'sample-map');
  assert.equal(point.value, null);
  assert.equal(point.details.state, 'unknown');
});
