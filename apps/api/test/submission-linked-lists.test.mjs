import assert from 'node:assert/strict';
import { randomBytes, randomUUID } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { createApp } from '../dist/app.js';

function curatedList(name) {
  const repository = 'example-org/' + name;
  return { schemaVersion: 1, revision: 1, id: 'github:' + repository, kind: 'curated-list', name, url: 'https://github.com/' + repository,
    topics: ['research'], accepts: ['saas'], method: 'github-pull-request', automation: 'prepared',
    target: { layout: 'markdown-list', repository, file: 'README.md', sections: 'by-heading', ordering: 'alphabetical' },
    entry: { template: '[{{name}}]({{url}}) - {{summary}}', summaryMaxLength: 120 }, pullRequest: { title: 'Add {{name}}' },
    policy: { generatedText: 'allowed' }, verifiedAt: '2026-12-07', staleAfterDays: 365 };
}
const research = curatedList('awesome-research');
const tools = curatedList('awesome-tools');
const related = links => ['# A list', '', '## Tools', '', '- [Alpha](https://alpha.example.com) - First.', '', '## Related lists', '',
  ...links.map(link => '- [A list](https://github.com/' + link + ')'), ''].join('\n');

function githubFixture() {
  const files = {
    'example-org/awesome-research': related(['example-org/awesome-postgres', 'example-org/awesome-tools']),
    'example-org/awesome-tools': related(['example-org/Awesome-Postgres', 'example-org/awesome-cli', 'example-org/awesome-research-desk']),
  };
  const json = (response, status, body) => {
    response.writeHead(status, { 'content-type': 'application/json' });
    response.end(JSON.stringify(body));
  };
  const server = createServer((request, response) => {
    const path = new URL(request.url, 'http://fixture').pathname;
    const repository = path.replace(/^\/repos\//, '').replace(/\/contents\/README\.md$/, '');
    const content = files[repository];
    if (path === '/search/issues') return json(response, 200, { items: [] });
    if (content === undefined) return json(response, 404, { message: 'Not Found' });
    if (!path.endsWith('/README.md')) return json(response, 200, { default_branch: 'main' });
    json(response, 200, { type: 'file', sha: 'blob-1', size: content.length, encoding: 'base64',
      content: Buffer.from(content).toString('base64') });
  });
  return { server, setList: (repository, links) => { files[repository] = related(links); } };
}

test('the lists a project\'s lists link to come from each entry\'s newest preparation', { timeout: 120000 }, async t => {
  const token = randomBytes(32).toString('hex');
  const folder = mkdtempSync(join(tmpdir(), 'pinler-linked-'));
  const files = [research, tools].map(playbook => {
    const file = join(folder, playbook.name + '.json');
    writeFileSync(file, JSON.stringify(playbook));
    return file;
  });
  const github = githubFixture();
  await new Promise(resolve => github.server.listen(0, '127.0.0.1', resolve));
  t.after(() => github.server.close());
  process.env.PINLER_GITHUB_API_URL = 'http://127.0.0.1:' + github.server.address().port;
  delete process.env.PINLER_GITHUB_READ_TOKEN;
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
    delete process.env.PINLER_GITHUB_API_URL;
  });
  await app.listen(0, '127.0.0.1');
  const origin = (await app.getUrl()) + '/v1';
  async function call(method, path, body) {
    const response = await fetch(origin + path, { method, body: body === undefined ? undefined : JSON.stringify(body),
      headers: { Authorization: 'Bearer ' + token, 'content-type': 'application/json' } });
    return { status: response.status, body: await response.json() };
  }
  const project = (await call('POST', '/projects', { name: 'Research desk', domain: 'research-desk.example.com' })).body;
  const path = '/projects/' + project.id;
  const saved = await call('PUT', path + '/profile', { name: 'Research desk', kind: 'saas', summary: 'Tracks research evidence.',
    description: 'A hosted research tracker.', websiteUrl: 'https://research-desk.example.com',
    repositoryUrl: 'https://github.com/example-org/awesome-research-desk', pricing: 'freemium', openSource: true,
    categories: ['research'] });
  assert.equal(saved.status, 200);
  assert.deepEqual((await call('GET', path + '/destination-candidates/lists')).body, []);

  const first = await call('POST', path + '/submissions', { destinationId: research.id });
  assert.equal(first.status, 201);
  const detail = (await call('GET', path + '/submissions/' + first.body.id)).body;
  assert.deepEqual(detail.events[0].detail.linkedLists, ['example-org/awesome-postgres', 'example-org/awesome-tools']);
  assert.equal((await call('POST', path + '/submissions', { destinationId: tools.id })).status, 201);

  const lists = await call('GET', path + '/destination-candidates/lists');
  assert.equal(lists.status, 200);
  const fromResearch = { id: research.id, name: research.name };
  const fromTools = { id: tools.id, name: tools.name };
  assert.deepEqual(lists.body, [
    { repository: 'example-org/Awesome-Postgres', url: 'https://github.com/example-org/Awesome-Postgres',
      linkedFrom: [fromTools, fromResearch] },
    { repository: 'example-org/awesome-cli', url: 'https://github.com/example-org/awesome-cli', linkedFrom: [fromTools] },
  ], 'a list in the catalog and the product\'s own repository are left out, and the most linked comes first');
  assert.deepEqual((await call('GET', path + '/destination-candidates/lists?limit=1&offset=1')).body.map(item => item.repository),
    ['example-org/awesome-cli']);

  github.setList('example-org/awesome-research', ['example-org/awesome-graphs']);
  assert.equal((await call('POST', path + '/submissions/' + first.body.id + '/refresh')).status, 200);
  const refreshed = (await call('GET', path + '/destination-candidates/lists')).body;
  assert.deepEqual(refreshed.map(item => [item.repository, item.linkedFrom.length]),
    [['example-org/awesome-cli', 1], ['example-org/awesome-graphs', 1], ['example-org/Awesome-Postgres', 1]],
    'a link the list no longer has counts no more');

  const elsewhere = await call('GET', '/projects/' + randomUUID() + '/destination-candidates/lists');
  assert.equal(elsewhere.status, 404);
});
