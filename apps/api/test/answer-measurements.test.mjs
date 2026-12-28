import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import test from 'node:test';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { projects, runs } from '../dist/schema.js';

test('coverage, citations, cohorts and reports count original answer receipts at the source date', async t => {
  const token = randomBytes(32).toString('hex');
  process.env.PINLER_API_KEYS = JSON.stringify({ research: token });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.PINLER_DB_DRIVER;
  if (process.env.PINLER_TEST_DATABASE_URL) process.env.DATABASE_URL = process.env.PINLER_TEST_DATABASE_URL;
  else delete process.env.DATABASE_URL;
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const db = app.get(ResearchDatabase).db;
  const [project] = await db.insert(projects).values({ tenant: 'research', name: 'Original answer dates',
    market: 'US', language: 'en', domain: 'example.org' }).returning();
  const base = (await app.getUrl()) + '/v1/projects/' + project.id;
  const day = offset => new Date(Date.now() - offset * 86400000);
  const label = offset => day(offset).toISOString().slice(0, 10);
  async function read(path) {
    const response = await fetch(base + path, { headers: { Authorization: 'Bearer ' + token } });
    assert.equal(response.status, 200);
    return response.json();
  }
  async function save({ runAge, captured, receipt, legacy, missing, noAnswer, method = 'search-surface', host = 'answer.example' }) {
    const id = randomUUID();
    const details = { engine: 'Measured engine', model: 'Observed model', prompt: 'Who is cited?', method,
      market: 'US', language: 'en', ...(captured ? { observedAt: captured } : {}),
      ...(receipt && !legacy ? { supplierSearchId: receipt } : {}) };
    const observations = noAnswer ? [{ kind: 'answer-availability', label: details.prompt, value: null,
      details: { ...details, status: 'no answer returned' } }] : [
      { kind: 'answer', label: details.prompt, value: 'A captured answer.', details },
      { kind: 'mention', label: 'Project', value: 0, details },
      { kind: 'cited-pages', label: 'Owned pages', value: 0, details: { ...details, coverage: missing ? 'partial' : 'supplied' } },
      { kind: 'citation', label: 'Recorded page', url: 'https://' + host + '/page', value: 'Reference', details }
    ];
    if (legacy) observations.push({ kind: 'collection-receipt', label: 'Supplier requests', value: 2,
      details: { receipts: [{ searchId: 'shared-initial-search' }, { searchId: receipt }] } });
    await db.insert(runs).values({ id, projectId: project.id, createdAt: day(runAge), series: '1'.repeat(64),
      providerId: 'serpapi', capability: 'answers', input: { prompt: details.prompt }, status: 'completed', observations });
    return id;
  }
  const captured = day(3).toISOString();
  const original = await save({ runAge: 3, captured, receipt: 'final-one', legacy: true });
  await save({ runAge: 1, captured, receipt: 'final-one' });
  await save({ runAge: 2, receipt: 'final-two', legacy: true, missing: true });
  await save({ runAge: 1, receipt: 'independent', noAnswer: true });
  await save({ runAge: 0, receipt: 'independent', noAnswer: true });
  await save({ runAge: 35, method: 'import', host: 'old.example' });
  await save({ runAge: 1, method: 'import', host: 'old.example' });
  await save({ runAge: 1, captured: day(40).toISOString(), receipt: 'old', host: 'old.example' });
  await db.insert(runs).values({ projectId: project.id, createdAt: day(2), series: '1'.repeat(64), providerId: 'serpapi',
    capability: 'answers', input: {}, status: 'completed', observations: [
      { kind: 'answer', label: 'Empty extension response', value: ' ', details: { engine: 'Measured engine' } }
    ] });
  const dashboard = await read('/dashboard?days=7');
  assert.deepEqual(dashboard.answerCoverage, [{ providerId: 'serpapi', engine: 'Measured engine', method: 'search-surface',
    samples: 2, noAnswer: 1, mentioned: 0, mentionKnown: 2, cited: 0, citationKnown: 1 }]);
  assert.deepEqual(dashboard.citationSources, [{ host: 'answer.example', citations: 2 }]);
  assert.equal(dashboard.runCounts.completed, 8);
  const windows = new URLSearchParams({ baselineFrom: label(14), baselineTo: label(8), currentFrom: label(7), currentTo: label(0) });
  const cohorts = await read('/answer-cohorts?' + windows);
  assert.equal(cohorts.current.samples, 3);
  assert.equal(cohorts.current.noAnswer, 1);
  assert.deepEqual(cohorts.current.citation, { positive: 0, known: 1, unknown: 1 });
  assert.ok(cohorts.current.evidence.some(item => item.runId === original));
  const report = await read('/reports/answer-topic-gaps');
  assert.equal(Object.values(report.coverage).reduce((total, count) => total + count, 0), 5);
});
