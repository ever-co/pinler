import assert from 'node:assert/strict';
import { test } from 'node:test';
import { describeProvider, planMetering, runProvider } from '../dist/index.js';

const ctx = { domain: 'project.example', market: 'DE', language: 'fr', credentials: { apiKey: 'test-only' } };
const prompt = 'Which page describes the process?';
const metadata = { status: 'Success', id: 'fixture-search', created_at: '2026-09-14T07:00:00Z' };
const url = 'https://research.example/claim';
const select = (observations, kind) => observations.find(item => item.kind === kind);
const capture = (input, context = ctx) => runProvider('searchapi', 'answers', { prompt, ...input }, context);

test('the installed answer operation declares the surface selector and preflights a single submission', () => {
  const operation = describeProvider('searchapi',ctx).operations.answers;
  assert.deepEqual(operation.fields.find(f => f.name === 'engine').options, ['google_ai_mode','chatgpt','gemini']);
  for (const engine of [undefined, 'google_ai_mode', 'chatgpt','gemini'])
    assert.deepEqual(planMetering('searchapi','answers',{prompt,engine}),{meteredRuns:1,plannedCalls:1,units:1});
});

for (const [engine, parameters, market, language] of [
  ['chatgpt', { country: 'de', web_search: 'true' }, 'DE', null],
  ['gemini', { gl: 'de' }, 'DE', 'it'],
]) {
  test(engine + ' archives one consumer turn with its returned identity, citations and locale evidence', async t => {
    const mock = t.mock.method(globalThis,'fetch',async (target, init) => {
      assert.equal(target.origin + target.pathname, 'https://www.searchapi.io/api/v1/search');
      assert.deepEqual(Object.fromEntries(target.searchParams), {engine,q:prompt,...parameters});
      assert.equal(new Headers(init.headers).get('Authorization'),'Bearer test-only');
      return Response.json({search_metadata:metadata,search_parameters:{engine,q:prompt,...parameters},
        response_metadata:{model:'fixture model',language:'it',detected_location:'Reading, UK',is_web_search_performed:false,
          conversation_token:'unused-secret'},
        markdown:'  A recorded statement.\n',text_blocks:[{answer:'A recorded statement.',reference_indexes:[0]}],
        reference_links:[{index:0,link:url,title:'Observed source'}],
        citations:[{index:23,source_indexes:[0]}],
        web_results:[{link:'https://uncited.example/'}],related_questions:[{question:'Another turn?'}]});
    });
    const {observations, cost} = await capture({engine});
    assert.equal(mock.mock.callCount(),1);
    assert.equal(cost,undefined);
    assert.doesNotMatch(JSON.stringify(observations), /unused-secret|uncited\.example|Another turn/);
    const answer = select(observations,'answer'), source = select(observations,'citation');
    assert.equal(answer.value,'  A recorded statement.\n');
    assert.equal(select(observations,'cited-pages').details.coverage,'supplied');
    for (const o of observations.filter(o=>o.kind!=='collection-receipt')) {
      assert.equal(o.details.engine,engine);
      assert.equal(o.details.method,'search-surface');
      assert.equal(o.details.model,'fixture model');
      assert.equal(o.details.modelSource,'provider');
      assert.equal(o.details.market,market);
      assert.equal(o.details.language,language);
      assert.equal(o.details.projectLanguage,'fr');
      assert.equal(o.details.requestedCountry,market);
      assert.equal(o.details.supplierSearchId,metadata.id);
      assert.equal(o.details.observedAt,metadata.created_at);
    }
    assert.equal(source.url,url);
    assert.equal(source.details.attachment,'provider-block');
    assert.equal(source.details.passages[0].quote,'A recorded statement.');
    assert.equal(answer.details.detectedLocation,engine==='gemini'?'Reading, UK':undefined);
    const receipt = select(observations,'collection-receipt');
    assert.equal(receipt.value,1);
    assert.equal(receipt.details.supplierRequests,1);
    if (engine === 'chatgpt') {
      assert.equal(receipt.details.webSearchRequested,true);
      assert.equal(receipt.details.webSearchPerformed,false);
      assert.deepEqual(receipt.details.reportedClaimEnds,{valid:1,unresolved:0,
        positions:[{characterOffset:23,sourceOrdinal:0,url}]});
    }
  });
}

test('unreturned locale, model and source fields remain unknown even with a configured project', async t => {
  let refs;
  t.mock.method(globalThis,'fetch',async target => {
    assert.equal(target.searchParams.get('gl'),'ca');
    assert.ok(!target.searchParams.has('hl'));
    return Response.json({ search_metadata:metadata, text_blocks:[{answer:'From a block.'}], reference_links:refs });
  });
  for (const [list,coverage,value] of [[undefined,'not supplied',null],[[],'supplied',0],
    [[{link:'invalid'}],'partial',null]]) {
    refs=list;
    const {observations} = await capture({engine:'gemini',country:'Ca'},{...ctx,market:'Montréal'});
    const answer=select(observations,'answer'), count=select(observations,'cited-pages');
    assert.equal(answer.value,'From a block.');
    assert.equal(answer.details.market,null);
    assert.equal(answer.details.marketSource,'not reported');
    assert.equal(answer.details.requestedCountry,'CA');
    assert.equal(answer.details.language,null);
    assert.equal(answer.details.model,undefined);
    assert.equal(count.details.coverage,coverage);
    assert.equal(count.value,value);
  }
});

test('a truncated turn and a bad claim-end marker preserve usable data and avoid false negatives', async t => {
  t.mock.method(globalThis,'fetch',async () => Response.json({search_metadata:metadata,markdown:'Bounded text.',
    response_metadata:{is_truncated:true},reference_links:[{index:0,link:url}],
    citations:[{index:5,source_indexes:[0,99]},{index:90,source_indexes:[0]}]}));
  const {observations} = await capture({engine:'chatgpt'});
  assert.equal(select(observations,'answer').details.truncated,true);
  assert.equal(select(observations,'mention').value,null);
  assert.equal(select(observations,'citation').url,url);
  assert.equal(select(observations,'cited-pages').details.coverage,'partial');
  assert.equal(select(observations,'cited-pages').value,null);
  assert.equal(select(observations,'collection-receipt').details.reportedClaimEnds.unresolved,2);
});

test('reordered and duplicate source IDs cannot attach a claim end to the wrong URL', async t => {
  t.mock.method(globalThis,'fetch',async () => Response.json({search_metadata:metadata,markdown:'A claim.',
    reference_links:[
      {index:1,link:'https://first.example/'}, {index:0,link:'https://second.example/'},
      {index:2,link:'https://third.example/'}, {index:2,link:'https://fourth.example/'},
      {index:4,link:url},
    ],
    text_blocks:[{answer:'A claim.',reference_indexes:[1]}],
    citations:[{index:8,source_indexes:[0,1,2,3,4]}]}));
  const {observations}=await capture({engine:'chatgpt'});
  const markers=select(observations,'collection-receipt').details.reportedClaimEnds;
  assert.deepEqual(markers,{positions:[{characterOffset:8,sourceOrdinal:4,url}],valid:1,unresolved:4});
  const block=observations.find(o=>o.kind==='citation' && o.url==='https://first.example/');
  assert.equal(block.details.attachment,'provider-block');
  assert.equal(block.details.passages[0].referenceIndex,1);
  assert.equal(block.details.passages[0].quote,'A claim.');
});

test('empty successful surfaces retain the receipt while supplier errors and conflicting identities fail', async t => {
  let result;
  t.mock.method(globalThis,'fetch',async () => Response.json({search_metadata:metadata,...result}));
  result = {search_parameters:{gl:'gb'},response_metadata:{model:'chosen',language:'en-GB'}};
  const {observations} = await capture({engine:'gemini'});
  const a = select(observations,'answer-availability');
  assert.equal(a.details.status,'no answer returned');
  assert.equal(a.details.market,'GB');
  assert.equal(a.details.requestedCountry,'DE');
  assert.equal(a.details.language,'en-GB');
  assert.equal(a.details.model,'chosen');
  assert.equal(select(observations,'cited-pages'),undefined);
  assert.equal(select(observations,'collection-receipt').details.supplierSearchId,metadata.id);
  for (const [payload,reason] of [
    [{error:'private example'},/could not complete/],
    [{search_parameters:{engine:'different'}},/another answer surface/],
    [{search_parameters:{q:'different'}},/another question/],
    [{text_blocks:[{unknown:true}]},/without readable answer/],
  ]) { result=payload; await assert.rejects(capture({engine:'gemini'}),reason); }
});

test('unknown selectors and unsupported explicit localization make no supplier call', async t => {
  const mock=t.mock.method(globalThis,'fetch',async()=>assert.fail('unexpected submission'));
  for(const engine of ['chatgpt','gemini']) await assert.rejects(capture({engine},{...ctx,market:'Montréal'}),/two-letter country/);
  assert.throws(() => planMetering('searchapi','answers',{prompt,engine:'perplexity'}));
  await assert.rejects(capture({engine:'perplexity'}));
  await assert.rejects(capture({engine:'unknown'}));
  await assert.rejects(capture({engine:0}));
  assert.equal(mock.mock.callCount(),0);
});
