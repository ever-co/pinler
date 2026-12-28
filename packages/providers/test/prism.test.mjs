import assert from 'node:assert/strict';
import { test } from 'node:test';
import { describeProvider, planMetering, runProvider } from '../dist/index.js';

const project = { domain: 'example.org', market: 'US', language: 'en', credentials: { apiKey: 'fixture-only' } };

function env(t, name, value) {
  const original = process.env[name];
  if (value === undefined) delete process.env[name];
  else process.env[name] = value;
  t.after(() => {
    if (original === undefined) delete process.env[name];
    else process.env[name] = original;
  });
}

test('each gateway validates its one-call estimate locally before a reservation', (t) => {
  const fetch = t.mock.method(globalThis,'fetch', () => { throw new Error('Unexpected supplier request'); });
  for (const limit of [undefined, 1, '2', 20]) {
    assert.deepEqual(planMetering('prism-places','places',{query:'coffee',near:'Newark',limit}),
      {meteredRuns:1,plannedCalls:1,units:1});
    assert.deepEqual(planMetering('prism-forums','discussions',{query:'opening hours',limit}),
      {meteredRuns:1,plannedCalls:1,units:1});
  }
  assert.throws(() => planMetering('prism-places','places',{query:'coffee'}));
  assert.throws(() => planMetering('prism-forums','discussions',{query:'opening hours',limit:21}));
  assert.equal(fetch.mock.callCount(),0);
});

test('each gateway requires its own operator-assigned origin and credential', (t) => {
  env(t,'PRISM_PLACES_API_ORIGIN','https://places.supplier.example');
  env(t,'PRISM_FORUMS_API_ORIGIN',undefined);
  env(t,'PRISM_PLACES_API_KEY','fixture');
  assert.equal(describeProvider('prism-places').configured,true);
  assert.equal(describeProvider('prism-places',{ credentials: {} }).configured,false);
  assert.equal(describeProvider('prism-forums',project).configured,false);
  for (const malformed of ['http://places.supplier.example', 'https://user@places.supplier.example', 'https://127.0.0.1', 'https://places.supplier.example/path']) {
    process.env.PRISM_PLACES_API_ORIGIN = malformed;
    assert.equal(describeProvider('prism-places',project).configured,false);
  }
});

test('local evidence preserves place identity, zero review counts, unknown sites and partial pages', async (t) => {
  env(t,'PRISM_PLACES_API_ORIGIN','https://places.supplier.example');
  t.mock.method(globalThis,'fetch', (target, options) => {
    const url = new URL(target);
    assert.equal(url.origin+url.pathname,'https://places.supplier.example/v1/places/search');
    assert.deepEqual(Object.fromEntries(url.searchParams),{ q:'coffee', near:'Newark, DE', limit:'3' });
    assert.equal(new Headers(options.headers).get('x-api-key'),'fixture-only');
    assert.equal(options.redirect,'error');
    return Response.json({ data: [
      { place_id:'a',name:'Sample cafe',website:'store.example.org',rating:4.2,reviews:0,lat:39.6,lng:-75.7,open_now:false },
      { place_id:'b',name:'Second cafe' }, { name:'Missing identifier' },
    ], meta: { count:3,next_page:'opaque' } });
  });
  const { observations, cost } = await runProvider('prism-places','places',{
    query:'coffee',near:'Newark, DE',limit:3,origin:'https://irrelevant.example',
  },project);
  const [coverage, first, second] = observations;
  assert.equal(cost,undefined);
  assert.equal(coverage.details.coverage,'partial');
  assert.equal(coverage.value,2);
  assert.equal(coverage.details.unusable,1);
  assert.equal(coverage.details.moreAvailable,true);
  assert.equal(first.value,4.2);
  assert.equal(first.details.reviewCount,0);
  assert.equal(first.details.projectWebsite,true);
  assert.equal(first.details.openNow,false);
  assert.equal(second.details.projectWebsite,null);
  assert.equal(second.value,null);
});

test('community research retains the returned wording and engagement, with a page distinct from missing data', async (t) => {
  env(t,'PRISM_FORUMS_API_ORIGIN','https://forum.supplier.example');
  let reply = {data:[{ id:'p-1',forum:'Measurement',title:'Which pages get cited?',score:0,num_comments:4,created_utc:1700000000 }],meta:{after:null}};
  t.mock.method(globalThis,'fetch',(target) => {
    const url = new URL(target);
    assert.equal(url.origin+url.pathname,'https://forum.supplier.example/v1/posts/search');
    assert.equal(url.searchParams.get('sort'),'new');
    return Response.json(reply);
  });
  const read=() => runProvider('prism-forums','discussions',{query:'citations'},project);
  const [coverage,post] = (await read()).observations;
  assert.equal(coverage.details.moreAvailable,false);
  assert.equal(post.details.postId,'p-1');
  assert.equal(post.label,'Which pages get cited?');
  assert.equal(post.value,0);
  assert.equal(post.details.comments,4);
  reply = {data:[],meta:{}};
  const empty = (await read()).observations[0];
  assert.equal(empty.value,0);
  assert.equal(empty.details.coverage,'supplied');
  assert.equal(empty.details.moreAvailable,null);
  reply = {error:'private supplier text'};
  await assert.rejects(read, {message:'The gateway returned no usable results envelope.'});
  await assert.rejects(runProvider('prism-forums','discussions',{query:'x',limit:true},project));
});
