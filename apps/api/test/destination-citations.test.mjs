import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { projects, runs } from '../dist/schema.js';

function directory(id, url) {
  return { schemaVersion: 1, revision: 1, id, kind: 'directory', name: id, url, description: 'A directory of research tools.',
    topics: ['research'], accepts: ['saas'], method: 'web-form', automation: 'prepared', form: { url: url + '/submit' },
    eligibility: [], requires: [], policy: { generatedText: 'allowed' }, cost: 'free', verifiedAt: '2026-12-07', staleAfterDays: 60 };
}

test('a destination the project\'s AI answers cite ranks higher and says how often it was cited', { timeout: 120000 }, async t => {
  const token = randomBytes(32).toString('hex');
  const folder = mkdtempSync(join(tmpdir(), 'pinler-cited-'));
  const files = [
    directory('directory:cited-example', 'https://www.cited.example.com'),
    directory('directory:quiet-example', 'https://quiet.example.com'),
    { ...directory('github:example-org/awesome-research', 'https://github.com/example-org/awesome-research'), kind: 'curated-list' },
  ].map(playbook => {
    const file = join(folder, playbook.id.replace(/[:/]/g, '-') + '.json');
    writeFileSync(file, JSON.stringify(playbook));
    return file;
  });
  process.env.PINLER_DESTINATION_FILES = files.join(',');
  process.env.PINLER_API_KEYS = JSON.stringify({ research: token });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.PINLER_DB_DRIVER;
  delete process.env.DATABASE_URL;
  const app = await createApp();
  t.after(async () => {
    await app.close();
    rmSync(folder, { recursive: true, force: true });
    delete process.env.PINLER_DESTINATION_FILES;
  });
  await app.listen(0, '127.0.0.1');
  const db = app.get(ResearchDatabase).db;
  const [project] = await db.insert(projects).values({ tenant: 'research', name: 'Cited destinations',
    market: 'US', language: 'en', domain: 'example.org' }).returning();
  const base = (await app.getUrl()) + '/v1/projects/' + project.id;
  async function call(method, path, body) {
    const response = await fetch(base + path, { method, body: body === undefined ? undefined : JSON.stringify(body),
      headers: { Authorization: 'Bearer ' + token, 'content-type': 'application/json' } });
    return { status: response.status, body: await response.json() };
  }
  const saved = await call('PUT', '/profile', { name: 'Research desk', kind: 'saas', summary: 'Tracks research evidence for a team.',
    description: 'A hosted research tracker.', websiteUrl: 'https://example.org', pricing: 'freemium', openSource: false,
    categories: ['research'] });
  assert.equal(saved.status, 200);

  const day = offset => new Date(Date.now() - offset * 86400000);
  async function answer(age, receipt, urls) {
    const details = { engine: 'Measured engine', model: 'Observed model', prompt: 'Which research tools are good?',
      method: 'search-surface', market: 'US', language: 'en', observedAt: day(age).toISOString(), supplierSearchId: receipt };
    const observations = [{ kind: 'answer', label: details.prompt, value: 'A captured answer.', details },
      ...urls.map(url => ({ kind: 'citation', label: 'Recorded page', url, value: 'Reference', details }))];
    await db.insert(runs).values({ id: randomUUID(), projectId: project.id, createdAt: day(age), series: '2'.repeat(64),
      providerId: 'serpapi', capability: 'answers', input: { prompt: details.prompt }, status: 'completed', observations });
  }
  await answer(1, 'first', ['https://www.cited.example.com/tools/research-desk', 'https://github.com/example-org/awesome-research']);
  await answer(2, 'second', ['https://cited.example.com/best-research-tools']);
  await answer(3, 'third', ['https://CITED.example.com/compare']);
  await answer(120, 'too-old', ['https://cited.example.com/archive']);
  await answer(4, 'fourth', ['https://reviews.example.net/a', 'https://www.reviews.example.net/b', 'https://blog.example.net/c',
    'https://docs.example.org/d']);

  const ranked = (await call('GET', '/destination-recommendations?limit=200')).body;
  const position = id => ranked.findIndex(item => item.destination.id === id);
  const reasonsOf = id => ranked[position(id)].reasons;
  assert.ok(position('directory:cited-example') < position('directory:quiet-example'));
  assert.ok(reasonsOf('directory:cited-example').includes('AI answers in this project cited cited.example.com 3 times in the last 90 days.'));
  assert.equal(reasonsOf('directory:quiet-example').some(reason => reason.startsWith('AI answers')), false);
  assert.equal(reasonsOf('github:example-org/awesome-research').some(reason => reason.startsWith('AI answers')), false,
    'a citation of GitHub says nothing about one list on it');
  const scoreOf = id => ranked[position(id)].score;
  assert.equal(scoreOf('directory:cited-example') - scoreOf('directory:quiet-example'), 10);

  const candidates = await call('GET', '/destination-candidates');
  assert.deepEqual(candidates.body, [{ site: 'reviews.example.net', citations: 2 }, { site: 'blog.example.net', citations: 1 }],
    'sites with a playbook, GitHub and the product\'s own domain are left out');
  assert.deepEqual((await call('GET', '/destination-candidates?limit=1&offset=1')).body, [{ site: 'blog.example.net', citations: 1 }]);
  const elsewhere = await fetch((await app.getUrl()) + '/v1/projects/' + randomUUID() + '/destination-candidates',
    { headers: { Authorization: 'Bearer ' + token } });
  assert.equal(elsewhere.status, 404);
});
