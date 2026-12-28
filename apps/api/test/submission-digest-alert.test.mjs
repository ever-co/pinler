import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { and, eq } from 'drizzle-orm';
import { AlertWorker } from '../dist/alert-worker.js';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { runs, submissionEvents } from '../dist/schema.js';
import { SubmissionDigest } from '../dist/submission-digest.js';

const directory = {
  schemaVersion: 1, revision: 1, id: 'directory:digest-example', kind: 'directory', name: 'Digest Example',
  url: 'https://directory.example.com', topics: ['mcp'], accepts: ['mcp-server'], method: 'web-form', automation: 'prepared',
  form: { url: 'https://directory.example.com/submit' }, eligibility: [], requires: [],
  policy: { generatedText: 'allowed' }, cost: 'free', verifiedAt: '2026-12-07', staleAfterDays: 365,
};
const day = 86_400_000;

test('a weekly summary records the week and alerts only when entries changed', { timeout: 120000 }, async t => {
  const key = randomBytes(32).toString('base64url');
  const folder = mkdtempSync(join(tmpdir(), 'pinler-digest-'));
  const playbook = join(folder, 'digest-example.json');
  writeFileSync(playbook, JSON.stringify(directory));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  process.env.PINLER_DESTINATION_FILES = playbook;
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha: key });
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
  async function request(method, path, body) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + key, 'content-type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body) });
    return { status: response.status, body: await response.json() };
  }
  const database = app.get(ResearchDatabase).db;
  const digest = app.get(SubmissionDigest);
  const worker = app.get(AlertWorker);

  const project = (await request('POST', '/projects', { name: 'Pg Bridge', domain: 'pg-bridge.example.com' })).body;
  const quiet = (await request('POST', '/projects', { name: 'Quiet', domain: 'quiet.example.com' })).body;
  const path = '/projects/' + project.id;
  await request('PUT', path + '/profile', { name: 'Pg Bridge', kind: 'mcp-server', summary: 'Query PostgreSQL databases from any MCP client.',
    description: 'A server that exposes read-only PostgreSQL queries.', repositoryUrl: 'https://github.com/example-org/pg-bridge',
    websiteUrl: 'https://pg-bridge.example.com', license: 'MIT', pricing: 'open-source', openSource: true, categories: ['databases'] });
  const draft = (await request('POST', path + '/submissions', { destinationId: directory.id })).body;
  const entry = path + '/submissions/' + draft.id;
  await request('POST', entry + '/approve', { contentHash: draft.contentHash });
  const listingUrl = 'https://directory.example.com/tools/pg-bridge';
  assert.equal((await request('POST', entry + '/result', { url: listingUrl, route: 'agent' })).body.state, 'sent');

  const rule = await request('POST', path + '/alert-rules', { trigger: 'submissions-weekly', sinkId: 'inbox' });
  assert.deepEqual([rule.status, rule.body.trigger], [200, 'submissions-weekly']);
  const digestRuns = projectId => database.select().from(runs)
    .where(and(eq(runs.projectId, projectId), eq(runs.capability, 'submission-digest'))).orderBy(runs.completedAt);
  const alerts = async () => {
    await worker.wake();
    return (await request('GET', path + '/alerts')).body;
  };

  const first = new Date(Date.now() + 1000);
  await digest.sendDue(first);
  const [week] = await digestRuns(project.id);
  assert.deepEqual([week.status, week.providerId], ['completed', 'pinler']);
  assert.deepEqual(week.observations, [{ kind: 'submission', label: 'Digest Example', value: 'sent', url: listingUrl,
    details: { submissionId: draft.id, destinationId: directory.id, from: null } }]);
  const sent = await alerts();
  assert.deepEqual(sent.map(alert => [alert.trigger, alert.runId, alert.capability, alert.delivery]),
    [['submissions-weekly', week.id, 'submission-digest', 'delivered']]);
  assert.deepEqual(await digestRuns(quiet.id), [], 'a project without the rule gets no summary');

  await digest.sendDue(new Date(first.getTime() + day));
  assert.equal((await digestRuns(project.id)).length, 1, 'one summary a week');

  await database.insert(submissionEvents).values({ submissionId: draft.id, kind: 'checked', state: 'listed',
    detail: { from: 'sent', reason: 'shown', url: listingUrl }, createdAt: new Date(first.getTime() + 2 * day) });
  await digest.sendDue(new Date(first.getTime() + 7 * day));
  const second = (await digestRuns(project.id))[1];
  assert.deepEqual(second.observations.map(item => [item.value, item.details.from]), [['listed', 'sent']]);
  assert.equal((await alerts()).length, 2);
  const history = await request('GET', path + '/runs?series=' + second.series);
  assert.deepEqual([history.status, history.body.map(item => item.id)], [200, [second.id, week.id]],
    'run history lists the earlier summaries of a project');

  await digest.sendDue(new Date(first.getTime() + 14 * day));
  const third = (await digestRuns(project.id))[2];
  assert.deepEqual(third.observations, [], 'a quiet week is recorded');
  assert.equal((await alerts()).length, 2, 'and sends nothing');
});
