import assert from 'node:assert/strict';

export async function commercialResearchChecks(call, waitFor, projectId, otherClient) {
  const scoped = { projectId, providerId: 'dataforseo' };
  const geo = { locationCode: 2724 },
    competitor = 'WWW.OTHER.EXAMPLE';
  const runs = new Map();
  const start = await call('get_usage');
  const cases = [
    ['keywords', { ...geo, keyword: 'packing cases' }, 'keyword', 0],
    ['competitors', geo, 'competitor', 12],
    ['domain', geo, 'domain-metric', 13],
    ['keyword-gap', { ...geo, competitor }, 'keyword-gap', 0],
    ['backlinks', {}, 'link-metric', 16],
    ['links', {}, 'backlink', 'packing'],
    ['link-gap', { competitor }, 'link-gap', 9],
  ];
  for (const [capability, input, kind, value] of cases) {
    const request = { ...scoped, capability, input, requestKey: 'contract-' + capability };
    const { id } = await call('run_research', request);
    assert.equal((await call('run_research', request)).id, id);
    const run = await completed(id);
    assert.equal(run.status, 'completed', capability);
    const first = run.observations.find((o) => o.kind === kind);
    assert.equal(first?.value, value, capability);
    assert.deepEqual(run.cost, { amount: 0.0123, currency: 'USD' });
    const receipt = run.observations.find((o) => o.kind === 'collection-receipt');
    assert.equal(receipt.value, 1);
    assert.equal(receipt.details.returnedRows, 1);
    assert.equal(receipt.details.totalMatchingRows, capability === 'backlinks' ? null : 40);
    if (Object.hasOwn(input, 'locationCode')) {
      assert.equal(first.details.location, 2724);
      assert.equal(first.details.language, 'en');
    } else {
      assert.equal(first.details.scope, 'backlink-index');
      assert.equal(Object.hasOwn(first.details, 'language'), false);
    }
    runs.set(capability, run);
  }
  assert.equal(runs.get('keywords').observations[0].details.cpcUnit, 'USD-per-click');
  assert.equal(
    runs.get('domain').observations.find((o) => o.label === 'etv').details.unit,
    'estimated-visits-per-month',
  );
  assert.equal(runs.get('competitors').observations[0].details.unit, 'shared-organic-keywords');
  const backlinks = runs.get('backlinks');
  const rank = backlinks.observations.find((o) => o.details?.metric === 'rank');
  assert.equal(rank.value, 37);
  assert.deepEqual(rank.details.scale, [0, 1000]);
  const { authority } = await call('get_dashboard', { projectId });
  assert.equal(authority.latest.runId, backlinks.id);
  assert.equal(authority.latest.rank, 37);
  assert.equal(authority.latest.referringDomains, 3);
  assert.equal(runs.get('keyword-gap').observations[0].details.position, 3);
  assert.equal(runs.get('keyword-gap').observations[0].details.absolutePosition, 4);
  const link = runs.get('links').observations[0];
  assert.equal(link.url, 'https://guide.example/resources');
  assert.equal(link.details.linkType, 'anchor');
  assert.equal(link.details.dofollow, false);
  const gap = runs.get('link-gap');
  const brief = await call('create_brief', { projectId, runId: gap.id });
  assert.equal(brief.runId, gap.id);
  assert.equal(brief.observations[brief.recommendations[0].evidence[0]].label, 'guide.example');
  assert.equal(
    (await otherClient.callTool({ name: 'get_run', arguments: { projectId, runId: gap.id } })).isError,
    true,
  );
  for (const [keyword, status] of [
    ['no matching row', 'completed'],
    ['invalid supplier task', 'failed'],
  ]) {
    const { id } = await call('run_research', {
      ...scoped,
      capability: 'keywords',
      input: { ...geo, keyword },
      requestKey: keyword.replaceAll(' ', '-'),
    });
    const run = await completed(id);
    assert.equal(run.status, status);
    if (status === 'completed') {
      assert.equal(run.cost.amount, 0);
      assert.equal(run.observations.length, 1);
      assert.equal(run.observations[0].details.status, 40102);
      assert.equal(run.observations[0].details.returnedRows, 0);
    } else {
      assert.equal(run.cost, null);
      assert.deepEqual(run.observations, []);
    }
  }
  assert.equal((await call('get_usage')).reservedUnits - start.reservedUnits, 9);

  function completed(id) {
    return waitFor(async () => {
      const run = await call('get_run', { projectId, runId: id });
      return ['completed', 'failed'].includes(run.status) && run;
    });
  }
}
