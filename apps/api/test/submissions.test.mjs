import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { eq } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { submissions } from '../dist/schema.js';
import { SubmissionTracker } from '../dist/submission-tracker.js';
import { SubmissionsService } from '../dist/submissions.service.js';

const list = {
  schemaVersion: 1, id: 'github:example-org/awesome-example', revision: 2, kind: 'curated-list', name: 'Awesome Example',
  url: 'https://github.com/example-org/awesome-example', topics: ['databases', 'search'], accepts: ['mcp-server'],
  method: 'github-pull-request', automation: 'automatic',
  target: { layout: 'markdown-list', repository: 'example-org/awesome-example', file: 'README.md', sections: 'by-heading',
    ordering: 'alphabetical' },
  entry: { template: '[{{name}}]({{repositoryUrl}}) - {{summary}}', summaryMaxLength: 120 },
  pullRequest: { title: 'Add {{name}}' },
  eligibility: [{ fact: 'repository.stars', min: 10, reason: 'The list takes projects with at least 10 stars.' }],
  policy: { generatedText: 'disclose', checklist: ['End the description with a period.'] },
  throughput: { mergedPullRequests90d: 40, measuredAt: '2026-12-01' },
  verifiedAt: '2026-12-07', staleAfterDays: 365,
};
const registry = {
  schemaVersion: 1, id: 'github:example-org/servers-example', revision: 1, kind: 'registry', name: 'Servers Example',
  url: 'https://github.com/example-org/servers-example', topics: ['servers'], accepts: ['mcp-server'],
  method: 'github-pull-request', automation: 'prepared',
  target: { layout: 'file-per-entry', repository: 'example-org/servers-example', path: 'entries/{{slug}}.json',
    content: '{"name": {{name|json}}, "url": {{url|json}}}' },
  pullRequest: { title: 'Add {{name}}' },
  eligibility: [{ fact: 'repository.stars', min: 5000, reason: 'Only projects with 5000 stars are listed.' }],
  policy: { generatedText: 'allowed' }, verifiedAt: null,
};
const directory = {
  schemaVersion: 1, id: 'directory:example-directory', revision: 1, kind: 'directory', name: 'Example Directory',
  url: 'https://directory.example.com', topics: ['tools'], accepts: ['saas'], method: 'web-form', automation: 'prepared',
  form: { url: 'https://directory.example.com/submit' }, policy: { generatedText: 'forbidden' }, verifiedAt: null,
};
// GitHub cannot read this list's repository, so its entry has no base branch to send from.
const publisher = {
  schemaVersion: 1, id: 'github:example-org/publisher-example', revision: 1, kind: 'registry', name: 'Example Publisher',
  url: 'https://github.com/example-org/publisher-example', topics: ['publishing'], accepts: ['mcp-server'],
  method: 'github-pull-request', automation: 'prepared',
  target: { layout: 'file-per-entry', repository: 'example-org/publisher-example', path: 'entries/{{slug}}.json',
    content: '{"name": {{name|json}}}' },
  pullRequest: { title: 'Add {{name}}' }, policy: { generatedText: 'allowed' }, verifiedAt: null,
};
const readme = ['# Awesome Example', '', '## Databases', '', '- [Alpha DB](https://github.com/a/alpha) - First.',
  '- [Quartz](https://github.com/q/quartz) - Last.', '', '## Search', '', '- [Beacon](https://github.com/b/beacon) - Search.', ''].join('\n');

function githubFixture() {
  const calls = [];
  let listFile = readme;
  let held = null;
  let pull = { state: 'open', merged_at: null, comments: [] };
  const json = (response, status, body) => {
    response.writeHead(status, { 'content-type': 'application/json' });
    response.end(JSON.stringify(body));
  };
  const server = createServer((request, response) => {
    const url = new URL(request.url, 'http://fixture');
    calls.push(request.method + ' ' + url.pathname);
    if (held && url.pathname === '/repos/example-org/pg-bridge') return held.push(() => reply(request, response, url));
    reply(request, response, url);
  });
  function reply(request, response, url) {
    if (request.method !== 'GET') return json(response, 405, { message: 'Read only' });
    switch (url.pathname) {
      case '/repos/example-org/awesome-example':
      case '/repos/example-org/servers-example':
        return json(response, 200, { default_branch: 'main' });
      case '/repos/example-org/awesome-example/contents/README.md':
        return json(response, 200, { type: 'file', sha: 'blob-1', size: listFile.length, encoding: 'base64',
          content: Buffer.from(listFile).toString('base64') });
      case '/repos/example-org/servers-example/branches/main':
        return json(response, 200, { commit: { sha: 'commit-1' } });
      case '/repos/example-org/pg-bridge':
        return json(response, 200, { created_at: '2026-01-10T00:00:00Z', stargazers_count: 42, forks_count: 3,
          license: { spdx_id: 'MIT', name: 'MIT License' }, archived: false, pushed_at: '2026-12-01T00:00:00Z' });
      case '/repos/example-org/pg-bridge/releases':
        return json(response, 200, [{ published_at: '2026-03-01T00:00:00Z' }, { published_at: '2026-02-01T00:00:00Z' }]);
      case '/repos/example-org/awesome-example/pulls/7':
        return json(response, 200, { html_url: 'https://github.com/example-org/awesome-example/pull/7', state: pull.state,
          merged_at: pull.merged_at, user: { login: 'maker' } });
      case '/repos/example-org/awesome-example/pulls/7/reviews':
        return json(response, 200, []);
      case '/repos/example-org/awesome-example/issues/7/comments':
        return json(response, 200, pull.comments);
      case '/search/issues':
        return json(response, 200, { items: [{ html_url: 'https://github.com/example-org/awesome-example/pull/7',
          state: 'closed', title: 'Add Pg Bridge', pull_request: { merged_at: null } }] });
      default:
        return json(response, 404, { message: 'Not Found' });
    }
  }
  // Holds the repository's answer, so a test can change the profile while GitHub is still answering.
  const hold = () => { held = []; };
  const waiting = () => held?.length ?? 0;
  const release = () => {
    const pending = held ?? [];
    held = null;
    for (const run of pending) run();
  };
  const setPull = value => { pull = { ...pull, ...value }; };
  return { server, calls, setList: value => { listFile = value; }, setPull, pull: () => pull, hold, waiting, release };
}

test('product profile, destination catalog and prepared submissions', { timeout: 120000 }, async t => {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  const folder = await mkdtemp(join(tmpdir(), 'pinler-destinations-'));
  const files = [];
  const playbooks = [['list.json', list], ['registry.json', registry], ['directory.json', directory], ['publisher.json', publisher]];
  for (const [name, playbook] of playbooks) {
    files.push(join(folder, name));
    await writeFile(join(folder, name), JSON.stringify(playbook));
  }
  const github = githubFixture();
  await new Promise(resolve => github.server.listen(0, '127.0.0.1', resolve));
  process.env.PINLER_GITHUB_API_URL = 'http://127.0.0.1:' + github.server.address().port;
  delete process.env.PINLER_GITHUB_READ_TOKEN;
  process.env.PINLER_DESTINATION_FILES = files.join(',');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(async () => {
    await app.close();
    github.server.close();
    delete process.env.PINLER_DESTINATION_FILES;
    delete process.env.PINLER_GITHUB_API_URL;
    await rm(folder, { recursive: true, force: true });
  });
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, body, token = alpha, headers = {}) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json', ...headers },
      body: body === undefined ? undefined : JSON.stringify(body) });
    return { status: response.status, body: await response.json() };
  }

  const search = await request('GET', '/destinations?q=servers');
  assert.equal(search.status, 200);
  assert.deepEqual(search.body.map(item => item.id).filter(id => id.startsWith('github:example-org/')),
    ['github:example-org/servers-example']);
  assert.equal((await request('GET', '/destinations?kind=forum')).status, 400);
  const lookup = await request('GET', '/destinations/lookup?id=' + encodeURIComponent(list.id));
  assert.equal(lookup.body.playbook.target.file, 'README.md');
  assert.equal(lookup.body.automation, 'automatic');
  assert.equal((await request('GET', '/destinations/lookup?id=github:example-org/missing')).status, 404);

  const project = (await request('POST', '/projects', { name: 'Pg Bridge', domain: 'pg-bridge.example.com' })).body;
  const path = '/projects/' + project.id;
  assert.equal((await request('GET', path + '/profile')).status, 404);
  assert.equal((await request('POST', path + '/submissions', { destinationId: list.id })).status, 404);
  const input = { name: 'Pg Bridge', kind: 'mcp-server', summary: 'Query PostgreSQL databases from any MCP client.',
    description: 'A server that exposes read-only PostgreSQL queries.', repositoryUrl: 'https://github.com/example-org/pg-bridge/',
    license: 'MIT', pricing: 'open-source', openSource: true, categories: ['databases'] };
  assert.equal((await request('PUT', path + '/profile', { ...input, kind: 'robot' })).status, 400);
  assert.equal((await request('PUT', path + '/profile', { ...input, repositoryUrl: 'https://gitlab.com/a/b' })).status, 400);
  assert.equal((await request('PUT', path + '/profile', { ...input, repositoryUrl: 'https://github.com/example-org/..' })).status, 400);
  const created = await request('PUT', path + '/profile', input);
  assert.equal(created.status, 200);
  assert.equal(created.body.revision, 1);
  assert.equal(created.body.repositoryUrl, 'https://github.com/example-org/pg-bridge');
  const hidden = ['reportShareHash', 'reportShareExpiresAt', 'listingBadgeId', 'listingBadgeCreatedAt'];
  assert.deepEqual(hidden.filter(field => Object.hasOwn(created.body, field)), []);
  const read = (await request('GET', path + '/profile')).body;
  assert.deepEqual(hidden.filter(field => Object.hasOwn(read, field)), []);
  assert.equal((await request('PUT', path + '/profile', input)).body.revision, 1);
  assert.equal((await request('GET', path + '/profile', undefined, beta)).status, 404);
  const facts = await request('POST', path + '/profile/facts');
  assert.equal(facts.status, 200);
  assert.deepEqual([facts.body.facts.stars, facts.body.facts.license, facts.body.facts.releaseCount, facts.body.facts.firstReleaseAt],
    [42, 'MIT', 2, '2026-02-01T00:00:00Z']);

  const recommended = (await request('GET', path + '/destination-recommendations')).body;
  const ids = recommended.map(item => item.destination.id);
  assert.ok(ids.indexOf(list.id) < ids.indexOf(registry.id));
  assert.equal(ids.includes(directory.id), false);
  const top = recommended.find(item => item.destination.id === list.id);
  assert.ok(top.reasons.some(reason => reason.includes('databases')));
  assert.ok(top.reasons.some(reason => reason.includes('Merged 40')));
  assert.equal(recommended.find(item => item.destination.id === registry.id).eligibility.eligible, false);

  const key = { 'idempotency-key': 'prepare-list-1' };
  const [first, replay] = await Promise.all([
    request('POST', path + '/submissions', { destinationId: list.id }, alpha, key),
    request('POST', path + '/submissions', { destinationId: list.id }, alpha, key),
  ]);
  assert.equal(first.status, 201);
  assert.equal(replay.body.id, first.body.id);
  assert.equal(first.body.requestKey, undefined);
  assert.equal(first.body.state, 'draft');
  assert.deepEqual(first.body.problems.map(problem => problem.code), ['section-required']);
  assert.deepEqual(first.body.sections, ['Databases', 'Search']);
  assert.match(first.body.change.pullRequest.body, /Prepared with Ever Pinler/);
  assert.equal((await request('POST', path + '/submissions', { destinationId: registry.id }, alpha, key)).status, 409);
  assert.equal((await request('POST', path + '/submissions', { destinationId: list.id })).status, 409);
  assert.equal((await request('GET', path + '/submissions/' + first.body.id, undefined, beta)).status, 404);

  const submission = path + '/submissions/' + first.body.id;
  const placed = await request('PATCH', submission, { section: 'Databases' });
  assert.equal(placed.status, 200);
  assert.deepEqual(placed.body.problems, []);
  assert.equal(placed.body.change.line, 6);
  assert.equal(placed.body.change.before, '- [Alpha DB](https://github.com/a/alpha) - First.');
  assert.equal(placed.body.change.entry,
    '- [Pg Bridge](https://github.com/example-org/pg-bridge) - Query PostgreSQL databases from any MCP client.');
  assert.deepEqual(placed.body.change.base, { branch: 'main', sha: 'blob-1' });
  assert.equal((await request('PATCH', submission, { section: 'Missing' })).body.problems[0].code, 'section-required');
  const restored = await request('PATCH', submission, { section: 'Databases' });
  assert.equal(restored.body.contentHash, placed.body.contentHash);

  const storage = app.get(ResearchDatabase);
  await storage.db.update(submissions).set({ state: 'approved', approvedHash: restored.body.contentHash, approvedAt: new Date() })
    .where(eq(submissions.id, first.body.id));
  const unchanged = await request('POST', submission + '/refresh');
  assert.equal(unchanged.body.state, 'approved');
  assert.equal(unchanged.body.approvedHash, restored.body.contentHash);
  assert.equal((await request('PATCH', submission, { entry: '[Pg Bridge](https://github.com/example-org/pg-bridge)\n- [Other](https://example.com)' })).status, 400);
  const edited = await request('PATCH', submission, { entry: '[Pg Bridge](https://github.com/example-org/pg-bridge) - Read-only PostgreSQL.' });
  assert.equal(edited.body.state, 'draft');
  assert.equal(edited.body.approvedHash, null);
  assert.notEqual(edited.body.contentHash, restored.body.contentHash);

  github.setList(readme.replace('- [Quartz]', '- [Pg Bridge](https://github.com/example-org/pg-bridge) - Already here.\n- [Quartz]'));
  const duplicate = await request('POST', submission + '/refresh');
  assert.ok(duplicate.body.problems.some(problem => problem.code === 'duplicate'));
  github.setList(readme);

  const detail = await request('GET', submission);
  assert.deepEqual(detail.body.events.map(event => event.kind).reverse(),
    ['prepared', 'edited', 'edited', 'edited', 'refreshed', 'edited', 'refreshed']);
  assert.equal(detail.body.events.at(-1).detail.earlierPullRequests[0].merged, false);

  const entryFile = await request('POST', path + '/submissions', { destinationId: registry.id });
  assert.equal(entryFile.status, 201);
  assert.equal(entryFile.body.change.file, 'entries/pg-bridge.json');
  assert.deepEqual(JSON.parse(entryFile.body.change.content), { name: 'Pg Bridge', url: 'https://github.com/example-org/pg-bridge' });
  assert.deepEqual(entryFile.body.change.base, { branch: 'main', sha: 'commit-1' });
  assert.deepEqual(entryFile.body.problems.map(problem => problem.code), ['ineligible']);
  assert.ok(entryFile.body.change.checklist.some(item => item.startsWith('Nobody has checked these rules yet')));
  const entryPath = path + '/submissions/' + entryFile.body.id;
  const ownSummary = 'Read-only PostgreSQL queries for MCP clients.';
  const rewritten = await request('PATCH', entryPath, { entry: ownSummary });
  assert.equal(rewritten.body.entryOverride, ownSummary);
  assert.equal(rewritten.body.change.summary, ownSummary);
  assert.equal(rewritten.body.change.pullRequest.body, 'Adds Pg Bridge: ' + ownSummary);
  assert.notEqual(rewritten.body.contentHash, entryFile.body.contentHash);
  assert.equal((await request('POST', entryPath + '/refresh')).body.change.summary, ownSummary);
  const generated = await request('PATCH', entryPath, { entry: null });
  assert.equal(generated.body.contentHash, entryFile.body.contentHash);
  assert.equal('summary' in generated.body.change, false);

  assert.equal((await request('POST', path + '/submissions/' + entryFile.body.id + '/skip')).body.state, 'skipped');
  assert.equal((await request('POST', path + '/submissions/' + entryFile.body.id + '/skip')).body.state, 'skipped');
  assert.equal((await request('POST', path + '/submissions/' + entryFile.body.id + '/withdraw')).status, 409);
  assert.equal((await request('PATCH', path + '/submissions/' + entryFile.body.id, { section: 'Databases' })).status, 409);
  assert.equal((await request('POST', submission + '/withdraw')).body.state, 'withdrawn');
  const again = await request('POST', path + '/submissions', { destinationId: list.id, section: 'Databases' });
  assert.equal(again.status, 201);
  assert.notEqual(again.body.id, first.body.id);

  const sending = path + '/submissions/' + again.body.id;
  assert.deepEqual(again.body.problems, []);
  assert.equal((await request('GET', sending + '/handoff')).status, 409);
  assert.equal((await request('POST', sending + '/approve', { contentHash: 'f'.repeat(64) })).status, 409);
  assert.equal((await request('POST', sending + '/approve', { contentHash: 'short' })).status, 400);
  assert.equal((await request('POST', sending + '/approve', { contentHash: again.body.contentHash }, beta)).status, 404);
  const service = app.get(SubmissionsService);
  const shown = (await storage.db.select().from(submissions).where(eq(submissions.id, again.body.id)))[0];
  const setStored = values => storage.db.update(submissions).set(values).where(eq(submissions.id, again.body.id));
  await setStored({ contentHash: 'e'.repeat(64) });
  service.row = async () => shown;
  assert.equal((await request('POST', sending + '/approve', { contentHash: again.body.contentHash })).status, 409);
  delete service.row;
  await setStored({ contentHash: again.body.contentHash });
  const approved = await request('POST', sending + '/approve', { contentHash: again.body.contentHash });
  assert.equal(approved.status, 200);
  assert.equal(approved.body.state, 'approved');
  assert.equal(approved.body.approvedHash, again.body.contentHash);
  const approvedTwice = await request('POST', sending + '/approve', { contentHash: again.body.contentHash });
  assert.equal(approvedTwice.body.approvedAt, approved.body.approvedAt);
  await setStored({ approvedHash: 'e'.repeat(64) });
  assert.equal((await request('GET', sending + '/handoff')).status, 409);
  assert.equal((await request('POST', sending + '/result', { url: 'https://github.com/example-org/awesome-example/pull/7' })).status, 409);
  await setStored({ approvedHash: again.body.contentHash });
  const beacon = '- [Beacon](https://github.com/b/beacon) - Search.';
  github.setList(readme.replace(beacon, beacon + '\n- [Pg Bridge](https://github.com/example-org/pg-bridge) - Already here.'));
  const listedElsewhere = await request('POST', sending + '/refresh');
  assert.equal(listedElsewhere.body.contentHash, again.body.contentHash);
  assert.deepEqual(listedElsewhere.body.problems.map(problem => problem.code), ['duplicate']);
  assert.deepEqual([listedElsewhere.body.state, listedElsewhere.body.approvedHash], ['draft', null]);
  github.setList(readme);
  assert.deepEqual((await request('POST', sending + '/refresh')).body.problems, []);
  const reapproved = await request('POST', sending + '/approve', { contentHash: again.body.contentHash });
  assert.equal(reapproved.body.state, 'approved');

  const handoff = await request('GET', sending + '/handoff');
  assert.equal(handoff.status, 200);
  assert.equal(handoff.body.change.branch, 'pinler/add-pg-bridge');
  assert.equal(handoff.body.change.line, 6);
  assert.equal(handoff.body.manualLink, 'https://github.com/example-org/awesome-example/edit/main/README.md');
  assert.ok(handoff.body.steps.some(step => step.includes('as line 6')));
  assert.equal(handoff.body.receipt, null);
  assert.equal((await request('GET', sending + '/handoff', undefined, beta)).status, 404);
  assert.equal((await request('GET', path + '/submissions/not-a-submission/handoff')).status, 400);

  const pullRequest = 'https://github.com/example-org/awesome-example/pull/7';
  assert.equal((await request('POST', sending + '/result', { url: 'https://github.com/other-org/awesome-example/pull/7' })).status, 400);
  assert.equal((await request('POST', sending + '/result', { url: pullRequest, extra: 1 })).status, 400);
  assert.equal((await request('POST', path + '/submissions/' + entryFile.body.id + '/result', { url: pullRequest })).status, 400);
  const sent = await request('POST', sending + '/result', { url: pullRequest, route: 'agent' });
  assert.equal(sent.status, 200);
  assert.equal(sent.body.state, 'sent');
  assert.equal(sent.body.route, 'agent');
  assert.deepEqual(sent.body.receipt, { kind: 'pull-request', url: pullRequest, number: 7 });
  assert.equal((await request('POST', sending + '/result', { url: pullRequest })).body.updatedAt, sent.body.updatedAt);
  const sameAgain = await request('POST', sending + '/result', { url: pullRequest.replace('example-org', 'Example-Org') + '/' });
  assert.equal(sameAgain.body.updatedAt, sent.body.updatedAt);
  assert.equal((await request('POST', sending + '/result', { url: pullRequest.replace('/7', '/8') })).status, 409);
  assert.equal((await request('PATCH', sending, { section: 'Search' })).status, 409);
  assert.equal((await request('POST', sending + '/withdraw')).status, 409);
  const afterSending = (await request('GET', sending + '/handoff')).body;
  assert.deepEqual([afterSending.receipt.number, afterSending.steps, afterSending.manualLink], [7, [], null]);
  assert.equal((await request('POST', path + '/submissions/' + entryFile.body.id + '/approve',
    { contentHash: entryFile.body.contentHash })).status, 409);

  const { ownSite, ...counts } = (await request('GET', path + '/submissions/summary')).body;
  assert.deepEqual(counts, { prepared: 0, sending: 0, needsYou: 0, sent: 1, accepted: 0, listed: 0, closed: 2, open: 1 });
  assert.equal(ownSite.site, 'pg-bridge.example.com');
  assert.deepEqual((await request('GET', path + '/submissions?state=skipped')).body.map(item => item.id), [entryFile.body.id]);
  assert.equal((await request('GET', path + '/submissions?state=lost')).status, 400);
  assert.equal((await request('GET', path + '/submissions', undefined, beta)).status, 404);
  const report = (await request('GET', path + '/submissions/report')).body;
  const sentLine = report.find(line => line.submissionId === sent.body.id);
  assert.deepEqual([sentLine.destination, sentLine.state, sentLine.route, sentLine.address],
    [sent.body.destination.name, 'sent', 'agent', pullRequest]);
  assert.equal(sentLine.stateSince, sentLine.sentAt, 'a sent entry stands where it is since it was sent');
  const prepared = report.map(line => line.preparedAt);
  assert.deepEqual(prepared, [...prepared].sort(), 'the oldest entry comes first');
  assert.equal((await request('GET', path + '/submissions/report', undefined, beta)).status, 404);
  assert.equal((await request('GET', path + '/submissions/report?limit=0')).status, 400);

  const checked = await request('POST', sending + '/check');
  assert.deepEqual([checked.status, checked.body.state, checked.body.updatedAt], [200, 'sent', sent.body.updatedAt]);
  assert.ok(checked.body.lastCheckedAt);
  github.setPull({ comments: [{ user: { login: 'keeper', type: 'User' }, created_at: '2026-12-08T09:00:00Z',
    html_url: 'https://github.com/example-org/awesome-example/pull/7#issuecomment-1' }] });
  const asked = await request('POST', sending + '/check');
  assert.equal(asked.body.state, 'needs_you');
  assert.equal((await request('GET', path + '/submissions/summary')).body.needsYou, 1);
  const withdrawSent = await request('POST', sending + '/withdraw');
  assert.equal(withdrawSent.status, 409);
  assert.match(withdrawSent.body.message, /already sent/);
  const askedEvent = (await request('GET', sending)).body.events[0];
  assert.deepEqual([askedEvent.kind, askedEvent.detail.reason, askedEvent.detail.url],
    ['checked', 'comment', 'https://github.com/example-org/awesome-example/pull/7#issuecomment-1']);
  const quiet = await request('POST', sending + '/check');
  assert.equal(quiet.body.updatedAt, (await request('GET', sending)).body.updatedAt);
  assert.equal((await request('GET', sending)).body.events.filter(event => event.kind === 'checked').length, 1);
  github.setPull({ comments: [...github.pull().comments, { user: { login: 'second-keeper', type: 'User' },
    created_at: '2026-12-08T10:00:00Z', html_url: 'https://github.com/example-org/awesome-example/pull/7#issuecomment-2' }] });
  const askedAgain = await request('POST', sending + '/check');
  assert.equal(askedAgain.body.state, 'needs_you');
  const againEvent = (await request('GET', sending)).body.events[0];
  assert.deepEqual([againEvent.kind, againEvent.detail.from, againEvent.detail.url],
    ['checked', 'needs_you', 'https://github.com/example-org/awesome-example/pull/7#issuecomment-2']);
  assert.equal((await request('POST', sending + '/check', undefined, beta)).status, 404);
  assert.equal((await request('POST', path + '/submissions/' + entryFile.body.id + '/check')).status, 409);

  github.setPull({ state: 'closed', merged_at: '2026-12-08T12:00:00Z' });
  await app.get(ResearchDatabase).db.update(submissions).set({ lastCheckedAt: null }).where(eq(submissions.id, sent.body.id));
  await app.get(SubmissionTracker).wake();
  const merged = await request('GET', sending);
  assert.equal(merged.body.state, 'accepted');
  assert.equal((await request('POST', sending + '/check')).status, 409);

  const ineligible = await request('POST', path + '/submissions', { destinationId: registry.id });
  assert.deepEqual(ineligible.body.problems.map(problem => problem.code), ['ineligible']);
  assert.equal((await request('POST', path + '/submissions/' + ineligible.body.id + '/approve',
    { contentHash: ineligible.body.contentHash })).status, 409);
  const unsendable = await request('POST', path + '/submissions', { destinationId: publisher.id });
  assert.deepEqual(unsendable.body.problems, []);
  const refused = await request('POST', path + '/submissions/' + unsendable.body.id + '/approve',
    { contentHash: unsendable.body.contentHash });
  assert.equal(refused.status, 409);
  assert.match(refused.body.message, /no way to send an entry to Example Publisher/);

  const renamed = await request('PUT', path + '/profile', { ...input, repositoryUrl: 'https://github.com/example-org/pg-bridge-next' });
  assert.equal(renamed.body.revision, 2);
  assert.equal(renamed.body.facts, null);
  await request('PUT', path + '/profile', input);
  github.hold();
  const reading = request('POST', path + '/profile/facts');
  while (github.waiting() === 0) await new Promise(resolve => setTimeout(resolve, 10));
  await request('PUT', path + '/profile', { ...input, repositoryUrl: 'https://github.com/example-org/pg-bridge-next' });
  github.release();
  assert.equal((await reading).status, 409);
  const afterRace = (await request('GET', path + '/profile')).body;
  assert.deepEqual([afterRace.repositoryUrl, afterRace.facts], ['https://github.com/example-org/pg-bridge-next', null]);

  const fresh = (await request('POST', '/projects', { name: 'Twin Save', domain: 'twin-save.example.com' })).body;
  const twins = await Promise.all([1, 2].map(() => request('PUT', '/projects/' + fresh.id + '/profile', input)));
  assert.deepEqual(twins.map(twin => [twin.status, twin.body.revision]), [[200, 1], [200, 1]]);
  assert.ok(github.calls.length > 0);
  assert.deepEqual([...new Set(github.calls.map(call => call.split(' ')[0]))], ['GET']);
});
