import { test } from 'node:test';
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { mkdtemp, readFile, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { eq } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { projects, runs } from '../dist/schema.js';
import { loadReports } from '../dist/report-definitions.js';

test('reject unsupported definitions before serving any report', async t => {
  const dir = await mkdtemp(join(tmpdir(), 'pinler-report-definition-'));
  t.after(() => rm(dir, { recursive: true, force: true }));
  const file = join(dir, 'report.json');
  const definition = JSON.parse(await readFile(new URL('./fixtures/source-availability-report.json', import.meta.url), 'utf8'));
  for (const invalid of [{version:2}, {capability:'all-projects'}, {groupBy:['question']}, {include:['unknown']},
    {include:[]}, {id:'answer-topic-gaps'}, {query:'other dataset'}]) {
    await writeFile(file, JSON.stringify({ ...definition, ...invalid }));
    assert.throws(() => loadReports(file), /reporting extension/);
  }
});

test('installed reporting definitions consume scoped observed evidence and authorization is checked on every read', {timeout: 120000}, async t => {
  const keys = { alpha: randomBytes(32).toString('hex'), beta: randomBytes(32).toString('hex') };
  process.env.PINLER_REPORT_DEFINITIONS = fileURLToPath(new URL('./fixtures/source-availability-report.json', import.meta.url));
  process.env.PINLER_API_KEYS = JSON.stringify(keys);
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const url = (await app.getUrl()) + '/v1';
  const db = app.get(ResearchDatabase).db;
  async function http(path, body, token = keys.alpha) {
    const res = await fetch(url + path, { method: body ? 'POST' : 'GET', headers: { authorization: 'Bearer ' + token,
      'content-type': 'application/json' }, body: body ? JSON.stringify(body) : undefined });
    return { status: res.status, cache: res.headers.get('cache-control'), value: await res.json() };
  }
  const project = (await http('/projects', { name: 'Observed gaps', domain: 'example.org' })).value;
  const route = '/projects/' + project.id;
  const report = route + '/reports/answer-topic-gaps', extension = route + '/reports/source-availability';
  const catalog = await http(route + '/reports?limit=1&offset=1');
  assert.equal(catalog.cache, 'private, no-store');
  assert.deepEqual([catalog.value.total, catalog.value.reports[0].id, catalog.value.reports[0].version], [2, 'source-availability', 1]);
  assert.equal((await http(report, undefined, 'bad')).status, 401);
  assert.equal((await http(report, undefined, keys.beta)).status, 404);
  assert.equal((await http(route + '/reports/bogus')).status, 404);
  assert.equal((await http(report + '?group=bad')).status, 400);
  assert.equal((await http(report + '?evidenceLimit=21')).status, 400);
  const query = 'How do I choose a bicycle?';
  const base = { prompt: query, engine: 'Recorded engine', answer: 'A captured answer.',
    comparisonDomains: 'rival.example', citations: ['https://shop.rival.example/guide', 'https://reference.example/info'] };
  async function capture(input) {
    const job = await http(route + '/runs', { providerId: 'answer-evidence', capability: 'answers', input });
    assert.equal(job.status, 202);
    for(let i=0; i<100; i++) {
      const result = (await http(route + '/runs/' + job.value.id)).value;
      if(result.status==='completed') return result;
      assert.notEqual(result.status,'failed');
      await sleep(100);
    }
    assert.fail('Capture did not complete.');
  }
  const first = await capture(base);
  await capture(base);
  await capture({ ...base, answer: 'Second independent capture.' });
  await capture({ ...base, prompt: 'What is a touring bicycle?' });
  await capture({ ...base, citations: ['https://example.org/owned','https://rival.example/guide'] });
  await capture({ ...base, citations: ['https://reference.example/info'] });
  await capture({ ...base, citations: [] });
  await capture({ ...base, citations: undefined });
  await capture({ ...base, citations: ['https://rival.example/guide','invalid'], engine: 'Second engine' });
  // Third-party collection with a mismatched citation scope cannot establish a verified gap.
  const ambiguous = first.observations.map(o => o.kind === 'citation' ? { ...o, details: { ...o.details, engine: 'Different engine' } } : o);
  const fixture = { projectId: project.id, providerId: 'recorded-surface', capability: 'answers', series: 'sample',
    status: 'completed', input: {}, observations: ambiguous };
  await db.insert(runs).values(fixture);
  await db.insert(runs).values({ ...fixture, observations: [{ kind:'answer-availability', label:query, value:null,
    details:{prompt:query,engine:'Recorded engine',method:'search-surface',status:'no answer returned'} }] });
  const measured = await http(report + '?limit=1&evidenceLimit=1');
  assert.equal(measured.status, 200, JSON.stringify(measured.value));
  assert.equal(measured.cache, 'private, no-store');
  const result = measured.value;
  assert.deepEqual(result.coverage, {'competing-no-owned':3,'owned-cited':1,'other-sources':1,'empty-list':1,
    'partial-list':1,'missing-list':1,'unattributed':1,'no-answer':1});
  assert.equal(result.totalGroups, 2);
  const [group] = result.groups;
  assert.equal(group.question, query);
  assert.equal(group.samples, 2);
  const older = (await http(report + '?group=' + group.key + '&evidenceLimit=1&evidenceOffset=1')).value.groups[0].evidence[0];
  assert.equal(older.runId, first.id);
  assert.equal(first.observations[older.citationIndex].url, 'https://shop.rival.example/guide');
  assert.equal(first.observations[older.coverageIndex].value, 0);
  assert.equal(first.observations[older.answerIndex].label, query);
  assert.equal((await http(report+'?limit=1&offset=1')).value.groups[0].question, 'What is a touring bicycle?');
  const custom = (await http(extension)).value;
  assert.equal(custom.definition.capability,'answer-citation-evidence');
  assert.deepEqual(custom.groups.map(g => g.engine), ['Recorded engine','Second engine']);
  assert.ok(!JSON.stringify(custom).includes('A captured answer.'));
  assert.ok(!JSON.stringify(custom).includes(keys.alpha));
  // Exercise revocation against persisted ownership, after a successful read with the same token.
  await db.update(projects).set({tenant:'beta'}).where(eq(projects.id, project.id));
  assert.equal((await http(report)).status, 404);
  assert.equal((await http(extension)).status, 404);
  assert.equal((await http(route + '/reports')).status, 404);
  assert.equal((await http(report, undefined, keys.beta)).status, 200);
});
