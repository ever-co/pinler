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

const token = 'ghp_' + 'f'.repeat(36);
const readme = ['# Awesome Example', '', '## Databases', '',
  '- [Alpha DB](https://github.com/example-org/alpha) - Query Alpha databases.',
  '- [Quartz Store](https://github.com/example-org/quartz) - Read Quartz tables.', ''].join('\n');

function listPlaybook(name, automation = 'automatic') {
  return {
    schemaVersion: 1, id: 'github:example-org/' + name, revision: 1, kind: 'curated-list', name: 'List ' + name,
    url: 'https://github.com/example-org/' + name, topics: ['databases'], accepts: ['mcp-server'],
    method: 'github-pull-request', automation,
    target: { layout: 'markdown-list', repository: 'example-org/' + name, file: 'README.md', sections: 'by-heading', ordering: 'alphabetical' },
    entry: { template: '[{{name}}]({{repositoryUrl}}) - {{summary}}', summaryMaxLength: 120 },
    pullRequest: { title: 'Add {{name}}' }, policy: { generatedText: 'allowed' }, verifiedAt: '2026-12-07', staleAfterDays: 365,
  };
}

const registryPlaybook = {
  schemaVersion: 1, id: 'registry:example-servers', revision: 1, kind: 'registry', name: 'Example Servers',
  url: 'https://servers.example.com', topics: ['mcp'], accepts: ['mcp-server'], method: 'registry-api', automation: 'automatic',
  registry: { api: 'mcp-registry' }, policy: { generatedText: 'allowed' }, verifiedAt: '2026-12-07', staleAfterDays: 365,
};

// A GitHub stand-in with lists, forks, branches and pull requests, and switches to fail a step.
function githubFixture() {
  const lists = new Map([['awesome-one', readme], ['awesome-two', readme], ['awesome-three', readme]]);
  const branches = new Map();
  const pulls = [];
  const state = { forks: 0, refuseFork: false, loseNextPullAnswer: false };
  const send = (response, status, body, headers = {}) => {
    response.writeHead(status, { 'content-type': 'application/json', ...headers });
    response.end(JSON.stringify(body));
  };
  const server = createServer(async (request, response) => {
    let raw = '';
    for await (const chunk of request) raw += chunk;
    const body = raw ? JSON.parse(raw) : {};
    const url = new URL(request.url, 'http://github');
    const route = request.method + ' ' + url.pathname;
    const authorized = request.headers.authorization === 'Bearer ' + token;
    if (route === 'GET /user') return send(response, 200, { login: 'maker' }, { 'x-oauth-scopes': 'public_repo' });
    if (route === 'GET /search/issues') return send(response, 200, { items: [] });
    let match = /^GET \/repos\/example-org\/([\w-]+)$/.exec(route);
    if (match && lists.has(match[1])) return send(response, 200, { default_branch: 'main' });
    match = /^GET \/repos\/example-org\/([\w-]+)\/contents\/README\.md$/.exec(route);
    if (match && lists.has(match[1])) {
      const content = lists.get(match[1]);
      return send(response, 200, { type: 'file', sha: 'blob-' + content.length, size: content.length, encoding: 'base64',
        content: Buffer.from(content).toString('base64') });
    }
    match = /^GET \/repos\/example-org\/([\w-]+)\/branches\/main$/.exec(route);
    if (match && authorized) return send(response, 200, { commit: { sha: 'head-' + lists.get(match[1]).length } });
    match = /^POST \/repos\/example-org\/([\w-]+)\/forks$/.exec(route);
    if (match && authorized) {
      if (state.refuseFork) return send(response, 403, { message: 'Resource not accessible' });
      state.forks += 1;
      return send(response, 202, { full_name: 'maker/' + match[1] });
    }
    match = /^POST \/repos\/maker\/([\w-]+)\/git\/refs$/.exec(route);
    if (match && authorized) {
      const key = match[1] + ':' + body.ref.replace('refs/heads/', '');
      if (branches.has(key)) return send(response, 422, { message: 'Reference already exists' });
      branches.set(key, lists.get(match[1]));
      return send(response, 201, { ref: body.ref });
    }
    match = /^GET \/repos\/maker\/([\w-]+)\/git\/ref\/heads\/(.+)$/.exec(route);
    if (match && authorized) return send(response, branches.has(match[1] + ':' + decodeURIComponent(match[2])) ? 200 : 404, {});
    match = /^(GET|PUT) \/repos\/maker\/([\w-]+)\/contents\/README\.md$/.exec(route);
    if (match && authorized) {
      const branch = match[1] === 'GET' ? url.searchParams.get('ref') : body.branch;
      const key = match[2] + ':' + branch;
      if (!branches.has(key)) return send(response, 404, { message: 'Not Found' });
      const current = branches.get(key);
      if (match[1] === 'GET') {
        return send(response, 200, { sha: 'blob-' + current.length, encoding: 'base64', content: Buffer.from(current).toString('base64') });
      }
      if (body.sha !== 'blob-' + current.length) return send(response, 409, { message: 'sha does not match' });
      branches.set(key, Buffer.from(body.content, 'base64').toString('utf8'));
      return send(response, 200, { content: {} });
    }
    match = /^(GET|POST) \/repos\/example-org\/([\w-]+)\/pulls$/.exec(route);
    if (match && authorized) {
      if (match[1] === 'GET') {
        return send(response, 200, pulls.filter(pull => pull.repository === match[2] && pull.head === url.searchParams.get('head')));
      }
      const pull = { repository: match[2], head: body.head, base: body.base, title: body.title, number: pulls.length + 7,
        html_url: 'https://github.com/example-org/' + match[2] + '/pull/' + (pulls.length + 7) };
      pulls.push(pull);
      if (state.loseNextPullAnswer) {
        state.loseNextPullAnswer = false;
        return send(response, 502, { message: 'Bad gateway' });
      }
      return send(response, 201, pull);
    }
    return send(response, 404, { message: 'Not Found' });
  });
  return { server, lists, branches, pulls, state };
}

test('Pinler sends an approved entry with the connected account, once, at a slow pace', { timeout: 120000 }, async t => {
  const key = randomBytes(32).toString('base64url');
  const folder = await mkdtemp(join(tmpdir(), 'pinler-send-'));
  const files = [];
  for (const playbook of [listPlaybook('awesome-one'), listPlaybook('awesome-two'), listPlaybook('awesome-three'),
    listPlaybook('awesome-own', 'prepared'), registryPlaybook]) {
    const file = join(folder, playbook.id.replace(/[:/]/g, '-') + '.json');
    files.push(file);
    await writeFile(file, JSON.stringify(playbook));
  }
  const github = githubFixture();
  github.lists.set('awesome-own', readme);
  await new Promise(resolve => github.server.listen(0, '127.0.0.1', resolve));
  process.env.PINLER_GITHUB_API_URL = 'http://127.0.0.1:' + github.server.address().port;
  // The stand-in lists no server, so the registry entry is new.
  process.env.PINLER_MCP_REGISTRY_URL = process.env.PINLER_GITHUB_API_URL;
  process.env.PINLER_DESTINATION_FILES = files.join(',');
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha: key });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  delete process.env.PINLER_SUBMISSION_SENDS_PER_DAY;
  const app = await createApp();
  t.after(async () => {
    await app.close();
    github.server.close();
    delete process.env.PINLER_DESTINATION_FILES;
    delete process.env.PINLER_GITHUB_API_URL;
    delete process.env.PINLER_MCP_REGISTRY_URL;
    delete process.env.PINLER_CREDENTIALS_SECRET;
    delete process.env.PINLER_SUBMISSION_SENDS_PER_DAY;
    await rm(folder, { recursive: true, force: true });
  });
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, body) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + key, 'content-type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body) });
    return { status: response.status, body: await response.json() };
  }
  const db = app.get(ResearchDatabase).db;
  const tracker = app.get(SubmissionTracker);
  async function sweepNow(id) {
    await tracker.wake();
    await db.update(submissions).set({ lastCheckedAt: null }).where(eq(submissions.id, id));
    await tracker.wake();
    return (await request('GET', path + '/submissions/' + id)).body;
  }

  const project = (await request('POST', '/projects', { name: 'Pg Bridge', domain: 'pg-bridge.example.com' })).body;
  const path = '/projects/' + project.id;
  await request('PUT', path + '/profile', { name: 'Pg Bridge', kind: 'mcp-server', summary: 'Query PostgreSQL databases from any MCP client.',
    description: 'A server that exposes read-only PostgreSQL queries.', repositoryUrl: 'https://github.com/example-org/pg-bridge',
    license: 'MIT', pricing: 'open-source', openSource: true, categories: ['databases'] });
  async function approved(name) {
    const draft = (await request('POST', path + '/submissions', { destinationId: 'github:example-org/' + name, section: 'Databases' })).body;
    const done = await request('POST', path + '/submissions/' + draft.id + '/approve', { contentHash: draft.contentHash });
    assert.equal(done.body.state, 'approved');
    return draft;
  }

  const one = await approved('awesome-one');
  const sendOne = path + '/submissions/' + one.id + '/send';
  assert.match((await request('POST', sendOne)).body.message, /Connect a GitHub account/);
  assert.equal((await request('PUT', '/github-connection', { token })).body.login, 'maker');

  github.state.loseNextPullAnswer = true;
  const sending = await request('POST', sendOne);
  assert.deepEqual([sending.status, sending.body.state], [200, 'sending']);
  await tracker.wake();
  const interrupted = (await request('GET', path + '/submissions/' + one.id)).body;
  assert.equal(interrupted.state, 'sending');
  assert.match(interrupted.error, /502/);
  const sent = await sweepNow(one.id);
  assert.equal(sent.state, 'sent');
  assert.equal(sent.route, 'connection');
  assert.equal(github.pulls.length, 1, 'the retry found the pull request instead of opening a second one');
  assert.deepEqual(sent.receipt, { kind: 'pull-request', url: 'https://github.com/example-org/awesome-one/pull/7', number: 7 });
  const branch = 'pinler/add-pg-bridge-' + one.id.slice(0, 8);
  assert.equal(github.pulls[0].head, 'maker:' + branch);
  assert.equal(github.pulls[0].base, 'main');
  const written = github.branches.get('awesome-one:' + branch).split('\n');
  assert.equal(written[5], '- [Pg Bridge](https://github.com/example-org/pg-bridge) - Query PostgreSQL databases from any MCP client.');
  assert.equal(written.length, readme.split('\n').length + 1);
  assert.equal((await request('POST', sendOne)).status, 409);

  const two = await approved('awesome-two');
  const paced = await request('POST', path + '/submissions/' + two.id + '/send');
  assert.equal(paced.status, 409);
  assert.match(paced.body.message, /limit of new entries: 1 in 24 hours/);
  const own = await approved('awesome-own');
  assert.match((await request('POST', path + '/submissions/' + own.id + '/send')).body.message, /open their own pull request/);
  const server = (await request('POST', path + '/submissions', { destinationId: registryPlaybook.id })).body;
  const serverPath = path + '/submissions/' + server.id;
  assert.equal((await request('POST', serverPath + '/approve', { contentHash: server.contentHash })).body.state, 'approved');
  const published = await request('POST', serverPath + '/send');
  assert.deepEqual([published.status, published.body.message],
    [409, 'Pinler sends pull requests only. Publish this entry from your agent or by hand.']);

  process.env.PINLER_SUBMISSION_SENDS_PER_DAY = '5';
  github.lists.set('awesome-two', readme.replace('## Databases\n\n', '## Databases\n\n- [Aardvark](https://github.com/example-org/aardvark) - Index logs.\n'));
  assert.equal((await request('POST', path + '/submissions/' + two.id + '/send')).body.state, 'sending');
  const changed = await sweepNow(two.id);
  assert.equal(changed.state, 'draft');
  assert.match(changed.error, /changed since you approved/);
  assert.equal(changed.approvedHash, null);
  assert.equal(github.pulls.length, 1);

  const three = await approved('awesome-three');
  github.state.refuseFork = true;
  await request('POST', path + '/submissions/' + three.id + '/send');
  const refused = await sweepNow(three.id);
  assert.equal(refused.state, 'uncertain');
  assert.match(refused.error, /did not let this account fork/);
  github.state.refuseFork = false;
  assert.equal((await request('POST', path + '/submissions/' + three.id + '/send')).body.state, 'sending');
  assert.equal((await sweepNow(three.id)).state, 'sent');
  assert.equal(github.pulls.length, 2);

  const again = await request('POST', path + '/submissions/' + two.id + '/approve', { contentHash: changed.contentHash });
  assert.deepEqual([again.body.state, again.body.error], ['approved', null]);
  await request('DELETE', '/github-connection');
  await db.update(submissions).set({ state: 'sending', lastCheckedAt: null }).where(eq(submissions.id, two.id));
  const stopped = await sweepNow(two.id);
  assert.equal(stopped.state, 'approved');
  assert.match(stopped.error, /disconnected/);
  assert.equal(github.pulls.length, 2);
});
