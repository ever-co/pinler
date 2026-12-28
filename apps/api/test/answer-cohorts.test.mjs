import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { test } from 'node:test';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { projects, runs } from '../dist/schema.js';

test('UTC answer cohorts preserve evidence, denominator and selector identity across both periods', async (t) => {
  const token = randomBytes(32).toString('hex'), other = randomBytes(32).toString('hex');
  process.env.PINLER_API_KEYS = JSON.stringify({ cohort: token, other });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  if (process.env.PINLER_TEST_DATABASE_URL) process.env.DATABASE_URL = process.env.PINLER_TEST_DATABASE_URL;
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl(), db = app.get(ResearchDatabase).db;
  const baseProject = { tenant: 'cohort', name: 'Answer test', domain: 'example.org', market: 'US', language: 'en' };
  const [project, sibling, foreign] = await db.insert(projects).values([baseProject, baseProject, { ...baseProject, tenant: 'other' }]).returning();
  const windows = { baselineFrom: '2024-02-01', baselineTo: '2024-02-29', currentFrom: '2024-03-01', currentTo: '2024-03-31' };
  const selectors = { engine: 'Recorded engine', method: 'model-api', model: 'actual-model-v1', market: 'US', language: 'en', prompt: 'Which sources?' };
  async function record({ day = '2024-02-29T20:00:00Z', at = day, context = {}, series = 'a'.repeat(64),
    projectId = project.id, mentioned = 1, cited = 0, noAnswer = false, input, status = 'completed',
    prefixMetadata = false, secondAnswer = false, providerId = 'recorded' } = {}) {
    const details = { ...selectors, ...context, ...(at ? { observedAt: at } : {}) };
    const id = randomUUID();
    const observations = noAnswer
      ? [{ kind: 'answer-availability', label: details.prompt, value: null, details: { ...details, status: 'no answer returned' } }]
      : [{ kind: 'answer', label: 'Observed answer', value: 'A recorded response.', details },
        { kind: 'mention', label: 'Example', value: mentioned, details },
        { kind: 'cited-pages', label: 'Distinct project URLs cited', value: cited, details: { ...details, coverage: cited === null ? 'not supplied' : 'supplied' } }];
    if (prefixMetadata) observations.unshift({ kind: 'source', label: 'Supplier', value: 'Captured' });
    if (secondAnswer) observations.push({ kind: 'answer', label: 'Another answer', value: 'Different text.', details });
    await db.insert(runs).values({ id, projectId, providerId, capability: 'answers', status, series,
      input: input ?? { prompt: details.prompt ?? '', capture: id }, observations, createdAt: new Date(day) });
    return id;
  }
  const url = (projectId, query) => origin + '/v1/projects/' + projectId + '/answer-cohorts?' + new URLSearchParams(query);
  async function request(projectId = project.id, query = windows, key = token) {
    const response = await fetch(url(projectId, query), { headers: { authorization: 'Bearer ' + key } });
    return { status: response.status, body: await response.json() };
  }
  const noRows = await request();
  assert.equal(noRows.status, 200);
  assert.equal(noRows.body.totalGroups, 0);
  assert.deepEqual(noRows.body.baseline.evidence, []);
  assert.equal(noRows.body.current.lastSampleAt, null);
  const current = '2024-03-01T00:00:00Z';
  const first = await record({ day: '2024-05-01T00:00:00Z', at: '2024-03-01T00:30:00+01:00' });
  const second = await record({ day: current, mentioned: 0, cited: 2 });
  await record({ day: current, mentioned: null, cited: null });
  const unavailable = await record({ day: current, noAnswer: true });
  await record({ day: '2024-04-01T00:00:00Z' }); // right end is exclusive at UTC midnight
  await record({ day: current, status: 'failed' });
  await record({ day: current, projectId: sibling.id });
  await record({ day: current, projectId: foreign.id });
  const data = (await request()).body;
  assert.equal(data.totalGroups, 1);
  assert.equal(data.comparableGroups, 1);
  const g = data.groups[0];
  assert.equal(g.prompt, selectors.prompt);
  assert.deepEqual(g.comparison, { status: 'comparable', mentionDeltaPp: -100, citationDeltaPp: 100 });
  assert.equal(g.baseline.lastSampleAt, '2024-02-29T23:30:00.000Z');
  assert.deepEqual(g.baseline.evidence.map(e => e.runId), [first]);
  assert.deepEqual(g.current.mention, { positive: 0, known: 1, unknown: 1 });
  assert.deepEqual(g.current.citation, { positive: 1, known: 1, unknown: 1 });
  assert.equal(g.current.returned, 2);
  assert.equal(g.current.noAnswer, 1);
  assert.equal(g.current.samples, 3);
  assert.ok(g.current.evidence.some(e => e.runId === unavailable && e.state === 'no-answer'));
  assert.ok(g.current.evidence.some(e => e.runId === second && e.dateSource === 'captured'));
  for (const link of [...g.baseline.evidence,...g.current.evidence]) {
    const stored = await fetch(origin + '/v1/projects/' + project.id + '/runs/' + link.runId, { headers: { authorization: 'Bearer ' + token } });
    assert.equal(stored.status, 200);
    assert.equal((await stored.json()).projectId, project.id);
  }
  for (const [field, value] of Object.entries({ engine: 'Alternate', method: 'search-surface', model: 'actual-model-v2',
    market: 'GB', language: 'fr', prompt: 'Which sources? Extra question' })) {
    await record({ day: current, context: { [field]: value } });
  }
  for (const noModel of [undefined, 'unknown']) {
    await record({ context: { model: noModel }, day: '2024-02-14T00:00:00Z' });
    await record({ context: { model: noModel }, day: current });
  }
  await record({ day: current, series: 'b'.repeat(64) });
  const replay = { context: { method: 'import' }, at: null, input: { prompt: selectors.prompt, answer: 'Unchanged capture' } };
  const earliest = await record(replay);
  await record({ ...replay, day: current, prefixMetadata: true });
  // An import predating both periods is still deduplicated against its later replay.
  const old = { ...replay, input: { prompt: selectors.prompt, answer: 'Older capture' } };
  await record({ ...old, day: '2023-01-01T00:00:00Z' });
  await record({ ...old, day: current });
  const full = (await request()).body;
  assert.equal(full.comparableGroups, 1);
  assert.equal(full.totalGroups, 10);
  assert.equal(full.current.evidence.length, 5);
  const imported = full.groups.find(row => row.method === 'import');
  assert.equal(imported.current.samples, 0);
  assert.deepEqual(imported.baseline.evidence.map(e => [e.runId,e.dateSource]), [[earliest,'run']]);
  const unknown = full.groups.find(row => row.model === null);
  assert.deepEqual(unknown.comparison, { status: 'unknown-context', mentionDeltaPp: null, citationDeltaPp: null });
  for (const row of full.groups.filter(x => x.comparison.status !== 'comparable')) {
    assert.equal(row.comparison.mentionDeltaPp, null);
    assert.equal(row.comparison.citationDeltaPp, null);
  }
  const paged = (await request(project.id, { ...windows, limit: '1', offset: '1' })).body;
  assert.deepEqual(paged.groups, full.groups.slice(1,2));
  assert.deepEqual(paged.current, full.current);
  assert.equal(paged.totalGroups, full.totalGroups);
  const nextEvidence = (await request(project.id, { ...windows, evidenceLimit: 2, evidenceOffset: 1 })).body;
  assert.deepEqual(nextEvidence.current.evidence, full.current.evidence.slice(1, 3));
  assert.equal(nextEvidence.current.samples, full.current.samples);
  assert.deepEqual(nextEvidence.groups.find(row => row.method === 'import').baseline.evidence, []);
  const sparse = { series: 'd'.repeat(64), mentioned: null, cited: null };
  await record(sparse);
  await record({ ...sparse, day: current });
  const matchedUnknown = (await request()).body.groups.find(row => row.series === sparse.series);
  assert.deepEqual(matchedUnknown.comparison, { status: 'comparable', mentionDeltaPp: null, citationDeltaPp: null });
  assert.equal(matchedUnknown.current.mention.known, 0);
  // Metrics without an attachment cannot identify which of two equally labelled answers they measured.
  await record({ series: 'e'.repeat(64), day: current, secondAnswer: true });
  const ambiguous = (await request()).body.groups.find(row => row.series === 'e'.repeat(64));
  assert.equal(ambiguous.current.samples, 2);
  assert.deepEqual(ambiguous.current.mention, { positive: 0, known: 0, unknown: 2 });
  for (const providerId of ['dataforseo', 'brave-answers', 'grok-search']) {
    for (const when of ['2024-02-05T00:00:00Z', current]) {
      await record({ projectId: sibling.id, providerId, day: when, context: { model: 'requested' },
        input: { prompt: selectors.prompt, model: 'requested' } });
      await record({ projectId: sibling.id, providerId, day: when, context: { model: 'requested', modelSource: 'provider' },
        input: { prompt: selectors.prompt, model: 'requested' } });
    }
  }
  await record({ projectId: sibling.id, providerId: 'dataforseo', day: current, at: '2024-03-01 00:30:00 +01:00',
    context: { model: 'explicit-version' }, input: { prompt: selectors.prompt, model: 'requested' } });
  for (const providerId of ['exa-answer', 'you-research']) {
    await record({ projectId: sibling.id, providerId });
    await record({ projectId: sibling.id, providerId, day: current,
      context: { market: null, language: null, marketSource: 'not reported', languageSource: 'not reported',
        projectMarket: 'US', projectLanguage: 'en' } });
  }
  const suppliers = (await request(sibling.id)).body.groups;
  for (const providerId of ['dataforseo', 'brave-answers', 'grok-search']) {
    const old = suppliers.find(row => row.providerId === providerId && row.model === null);
    assert.equal(old.comparison.status, 'unknown-context');
    assert.equal(old.current.samples, 1);
    const proven = suppliers.find(row => row.providerId === providerId && row.model === 'requested');
    assert.equal(proven.comparison.status, providerId === 'brave-answers' ? 'comparable' : 'unknown-context');
    assert.equal(proven.current.samples, 1);
  }
  for (const providerId of ['dataforseo', 'exa-answer', 'you-research', 'grok-search']) {
    const byProvider = suppliers.filter(row => row.providerId === providerId);
    assert.ok(byProvider.length);
    for (const row of byProvider) {
      assert.deepEqual([row.market, row.language, row.comparison.status], [null, null, 'unknown-context']);
      assert.equal(row.comparison.citationDeltaPp, null);
      for (const period of [row.baseline, row.current]) {
        assert.deepEqual(period.mention, { positive: period.returned, known: period.returned, unknown: 0 });
        assert.deepEqual(period.citation, { positive: 0, known: period.returned, unknown: 0 });
      }
    }
    if (providerId === 'exa-answer' || providerId === 'you-research') {
      assert.deepEqual([byProvider[0].baseline.samples, byProvider[0].current.samples], [1, 1]);
    }
  }
  const oldVersion = suppliers.find(row => row.model === 'explicit-version');
  assert.equal(oldVersion.baseline.evidence[0].dateSource, 'captured');
  assert.equal(oldVersion.baseline.lastSampleAt, '2024-02-29T23:30:00.000Z');
  assert.equal((await request(foreign.id)).status, 404);
  assert.equal((await request(project.id, windows, other)).status, 404);
  assert.equal((await request(project.id, windows, 'invalid')).status, 401);
  for (const invalid of [{ currentFrom: '2024-02-29' }, { baselineFrom: '2023-02-29' }, { baselineTo: '2024-01-15' },
    { baselineFrom: '2022-01-01' }, { currentTo: '2024-02-30' }, { limit: 0 }, { evidenceLimit: 21 },
    { evidenceOffset: -1 }, { baselineTo: '' }]) {
    assert.equal((await request(project.id, { ...windows, ...invalid })).status, 400);
  }
});
