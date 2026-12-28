import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { eq } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { submissions } from '../dist/schema.js';

function directory(name, topics, extra = {}) {
  const slug = name.toLowerCase().replaceAll(' ', '-');
  return {
    schemaVersion: 1, revision: 1, id: 'directory:' + slug, kind: 'directory', name,
    url: 'https://' + slug + '.example.com', topics, accepts: ['other'], method: 'web-form', automation: 'prepared',
    form: { url: 'https://' + slug + '.example.com/submit' }, eligibility: [], requires: [],
    policy: { generatedText: 'allowed' }, cost: 'free', verifiedAt: '2026-12-07', staleAfterDays: 365, ...extra,
  };
}

const first = directory('First Directory', ['databases']);
const second = directory('Second Directory', ['tools']);
// Needs First Directory to list the product before it takes an entry.
const follower = directory('Follower Directory', ['databases'],
  { requires: [{ destination: first.id, state: 'listed' }] });
const closedSource = directory('Closed Directory', ['databases'],
  { eligibility: [{ fact: 'profile.openSource', equals: false, reason: 'Takes closed-source products only.' }] });
const list = {
  schemaVersion: 1, revision: 1, id: 'github:example-org/awesome-bridges', kind: 'curated-list', name: 'Awesome Bridges',
  url: 'https://github.com/example-org/awesome-bridges', topics: ['databases', 'mcp'], accepts: ['other'],
  method: 'github-pull-request', automation: 'prepared',
  target: { layout: 'markdown-list', repository: 'example-org/awesome-bridges', file: 'README.md', sections: 'by-heading',
    ordering: 'alphabetical' },
  entry: { template: '[{{name}}]({{repositoryUrl}}) - {{summary}}', summaryMaxLength: 120 },
  pullRequest: { title: 'Add {{name}}' }, eligibility: [], requires: [], policy: { generatedText: 'allowed' },
  throughput: { mergedPullRequests90d: 60, measuredAt: '2026-12-01' }, verifiedAt: '2026-12-07', staleAfterDays: 365,
};

test('a removed or declined entry suggests the next destinations of its kind first', { timeout: 120000 }, async t => {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  const folder = mkdtempSync(join(tmpdir(), 'pinler-replacements-'));
  const files = [first, second, follower, closedSource, list].map(playbook => {
    const file = join(folder, playbook.id.replace(/[^a-z0-9]+/g, '-') + '.json');
    writeFileSync(file, JSON.stringify(playbook));
    return file;
  });
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  process.env.PINLER_DESTINATION_FILES = files.join(',');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(async () => {
    await app.close();
    delete process.env.PINLER_DESTINATION_FILES;
  });
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, body, key = alpha) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + key, 'content-type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body) });
    return { status: response.status, body: await response.json() };
  }
  const database = app.get(ResearchDatabase).db;
  const closeAs = (id, state) => database.update(submissions).set({ state }).where(eq(submissions.id, id));

  const project = (await request('POST', '/projects', { name: 'Pg Bridge', domain: 'pg-bridge.example.com' })).body;
  const path = '/projects/' + project.id;
  await request('PUT', path + '/profile', { name: 'Pg Bridge', kind: 'other', summary: 'Query PostgreSQL databases from any MCP client.',
    description: 'A server that exposes read-only PostgreSQL queries.', repositoryUrl: 'https://github.com/example-org/pg-bridge',
    websiteUrl: 'https://pg-bridge.example.com', license: 'MIT', pricing: 'open-source', openSource: true, categories: ['databases'] });
  const ranked = (await request('GET', path + '/destination-recommendations')).body.map(item => item.destination.id);
  assert.ok(ranked.indexOf(list.id) < ranked.indexOf(second.id), 'the list ranks above the second directory');

  const entry = (await request('POST', path + '/submissions', { destinationId: first.id })).body;
  const replacements = path + '/submissions/' + entry.id + '/replacements';
  const early = await request('GET', replacements);
  assert.deepEqual([early.status, early.body.message], [409, 'Only a removed or declined entry has replacements.']);

  await closeAs(entry.id, 'removed');
  const removed = await request('GET', replacements);
  assert.equal(removed.status, 200);
  assert.deepEqual(removed.body.map(item => item.destination.id), [second.id, list.id],
    'the same kind first, without the used, blocked or unqualified destinations');
  assert.equal(removed.body[0].submission, null);
  assert.ok(removed.body[0].reasons.length > 0);

  const next = (await request('POST', path + '/submissions', { destinationId: second.id })).body;
  assert.deepEqual((await request('GET', replacements)).body.map(item => item.destination.id), [list.id]);
  await closeAs(next.id, 'declined');
  const declined = await request('GET', path + '/submissions/' + next.id + '/replacements');
  assert.deepEqual(declined.body.map(item => item.destination.id), [list.id]);

  assert.equal((await request('GET', replacements, undefined, beta)).status, 404);
  assert.equal((await request('GET', path + '/submissions/00000000-0000-4000-8000-000000000000/replacements')).status, 404);
});
