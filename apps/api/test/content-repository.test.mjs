import assert from 'node:assert/strict';
import { createHash, randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import pg from 'pg';
import { createApp } from '../dist/app.js';
import { ContentRepositoryPublisher, ContentRepositorySyncService } from '../dist/content-repository-sync.js';

const token = 'ghp_' + 'r'.repeat(36);
const filler = (count) => Array.from({ length: count }, (_, index) => 'word' + index).join(' ');
const body = 'Salon no-shows cost a chair a full slot.\n\n## Reminders\n\n' + filler(320);
const meta = 'Why salon clients miss appointments, and the reminder and deposit habits that bring the empty slots back.';
const blob = (content) => createHash('sha1').update('blob ' + Buffer.byteLength(content) + '\0').update(content).digest('hex');

// A GitHub stand-in for one site repository: files per branch, pull requests, and merging one into main.
function githubFixture() {
  const branches = new Map([['main', new Map([['content/blog/about.md', '# About\n']])]]);
  const pulls = [];
  const state = { canPush: true, failWrites: 0 };
  const send = (response, status, payload, headers = {}) => {
    response.writeHead(status, { 'content-type': 'application/json', ...headers });
    response.end(JSON.stringify(payload));
  };
  const server = createServer(async (request, response) => {
    let raw = '';
    for await (const chunk of request) raw += chunk;
    const payload = raw ? JSON.parse(raw) : {};
    const url = new URL(request.url, 'http://github');
    const route = request.method + ' ' + url.pathname;
    if (request.headers.authorization !== 'Bearer ' + token) return send(response, 401, { message: 'Bad credentials' });
    if (route === 'GET /user') return send(response, 200, { login: 'maker' }, { 'x-oauth-scopes': 'repo' });
    if (route === 'GET /repos/acme/website') {
      return send(response, 200, { default_branch: 'main', private: true, permissions: { push: state.canPush } });
    }
    let match = /^GET \/repos\/acme\/website\/branches\/(.+)$/.exec(route);
    if (match) return send(response, 200, { commit: { sha: 'head-' + decodeURIComponent(match[1]) } });
    if (route === 'POST /repos/acme/website/git/refs') {
      const name = payload.ref.replace('refs/heads/', '');
      if (branches.has(name)) return send(response, 422, { message: 'Reference already exists' });
      branches.set(name, new Map(branches.get(payload.sha.replace('head-', ''))));
      return send(response, 201, { ref: payload.ref });
    }
    match = /^GET \/repos\/acme\/website\/git\/ref\/heads\/(.+)$/.exec(route);
    if (match) return send(response, branches.has(decodeURIComponent(match[1])) ? 200 : 404, {});
    match = /^(GET|PUT|DELETE) \/repos\/acme\/website\/contents\/(.+)$/.exec(route);
    if (match) {
      const file = match[2].split('/').map(decodeURIComponent).join('/');
      const branch = match[1] === 'GET' ? url.searchParams.get('ref') : payload.branch;
      const files = branches.get(branch);
      if (!files) return send(response, 404, { message: 'No commit found for the ref' });
      const current = files.get(file);
      if (match[1] === 'GET') {
        if (current === undefined) return send(response, 404, { message: 'Not Found' });
        return send(response, 200, { sha: blob(current), encoding: 'base64', content: Buffer.from(current).toString('base64') });
      }
      if (current !== undefined && payload.sha !== blob(current)) return send(response, 409, { message: 'sha does not match' });
      if (state.failWrites > 0) {
        state.failWrites -= 1;
        return send(response, 502, { message: 'Server Error' });
      }
      if (match[1] === 'DELETE') {
        if (current === undefined) return send(response, 404, { message: 'Not Found' });
        files.delete(file);
        return send(response, 200, { commit: {} });
      }
      files.set(file, Buffer.from(payload.content, 'base64').toString('utf8'));
      return send(response, current === undefined ? 201 : 200, { content: { sha: blob(files.get(file)) } });
    }
    if (route === 'GET /repos/acme/website/pulls') {
      return send(response, 200, pulls.filter(pull => 'acme:' + pull.head.ref === url.searchParams.get('head')));
    }
    if (route === 'POST /repos/acme/website/pulls') {
      const pull = { number: pulls.length + 12, state: 'open', head: { ref: payload.head }, base: { ref: payload.base },
        title: payload.title, body: payload.body, grant: payload.maintainer_can_modify,
        html_url: 'https://github.com/acme/website/pull/' + (pulls.length + 12) };
      pulls.push(pull);
      return send(response, 201, pull);
    }
    match = /^GET \/repos\/acme\/website\/pulls\/(\d+)$/.exec(route);
    if (match) return send(response, 200, pulls.find(pull => pull.number === Number(match[1])));
    match = /^PATCH \/repos\/acme\/website\/pulls\/(\d+)$/.exec(route);
    if (match) {
      const pull = pulls.find(item => item.number === Number(match[1]));
      pull.title = payload.title;
      return send(response, 200, pull);
    }
    return send(response, 404, { message: 'Not Found' });
  });
  const merge = (number) => {
    const pull = pulls.find(item => item.number === number);
    branches.set(pull.base.ref, new Map(branches.get(pull.head.ref)));
    pull.state = 'closed';
  };
  return { server, branches, pulls, state, merge };
}

// Only an explicitly designated acceptance database may replace the in-memory test database.
const acceptanceDatabase = process.env.PINLER_TEST_DATABASE_URL;

async function start(t, database) {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  const github = githubFixture();
  await new Promise(resolve => github.server.listen(0, '127.0.0.1', resolve));
  process.env.PINLER_GITHUB_API_URL = 'http://127.0.0.1:' + github.server.address().port;
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  if (database) process.env.DATABASE_URL = database;
  const app = await createApp();
  t.after(async () => {
    await app.close();
    github.server.close();
    delete process.env.PINLER_GITHUB_API_URL;
    delete process.env.DATABASE_URL;
  });
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, payload, key = alpha) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + key, 'content-type': 'application/json' },
      body: payload === undefined ? undefined : JSON.stringify(payload) });
    const text = await response.text();
    return { status: response.status, body: text ? JSON.parse(text) : undefined };
  }
  const project = (await request('POST', '/projects', { name: 'Slotwise', domain: 'slotwise.example.com' })).body;
  const path = '/projects/' + project.id + '/content';
  const added = await request('POST', path + '/headlines', { headlines: [
    { headline: 'How to cut no-shows at a salon', keyword: 'salon no-shows' },
  ] });
  const created = (await request('POST', path + '/headlines/' + added.body.inserted[0].id + '/article',
    { metaDescription: meta, markdown: body })).body;
  const article = path + '/articles/' + created.id;
  const publisher = app.get(ContentRepositoryPublisher);
  async function settled(done) {
    for (let attempt = 0; attempt < 200; attempt++) {
      await publisher.wake();
      const list = (await request('GET', path + '/repository-syncs')).body;
      if (done(list)) return list;
      await delay(50);
    }
    throw new Error('The repository syncs did not settle.');
  }
  async function approveAndPublish(contentHash) {
    await request('POST', article + '/approve', { contentHash });
    return request('POST', article + '/publish', { contentHash });
  }
  return { app, request, beta, path, article, created, github, settled, approveAndPublish };
}

const finished = (count) => (list) => list.length === count && list.every(sync => !['queued', 'sending'].includes(sync.state));

test('the repository settings are checked against what the connected account can do', { timeout: 60000 }, async t => {
  const { request, beta, path, github } = await start(t);
  const save = (settings, key) => request('PATCH', path + '/repository', settings, key);
  assert.deepEqual((await request('GET', path + '/repository')).body,
    { repository: null, branch: null, folder: '', extension: 'md', enabled: false, updatedAt: null });
  assert.equal((await save({ repository: 'acme/website' }, beta)).status, 404);
  assert.equal((await request('POST', path + '/repository/check')).status, 409);
  assert.match((await save({ folder: 'content' })).body.message, /owner\/name/);
  assert.match((await save({ repository: 'https://github.com/acme/website' })).body.message, /owner\/name/);
  assert.match((await save({ repository: 'acme/website', folder: '../etc' })).body.message, /folder inside/);
  assert.match((await save({ repository: 'acme/website', branch: '-main' })).body.message, /valid branch/);
  assert.equal((await save({ repository: 'acme/website', extension: 'html' })).status, 400);
  const saved = await save({ repository: ' acme/website ', folder: '/content/blog/', extension: 'mdx' });
  assert.deepEqual([saved.body.repository, saved.body.folder, saved.body.extension, saved.body.enabled, saved.body.branch],
    ['acme/website', 'content/blog', 'mdx', true, null]);
  assert.equal((await save({ branch: 'release/site' })).body.branch, 'release/site');
  assert.equal((await save({ branch: null })).body.branch, null);

  assert.match((await request('POST', path + '/repository/check')).body.message, /Connect GitHub/);
  assert.equal((await request('PUT', '/github-connection', { token })).status, 200);
  const check = (await request('POST', path + '/repository/check')).body;
  assert.deepEqual([check.found, check.canPush, check.defaultBranch, check.login], [true, true, 'main', 'maker']);
  github.state.canPush = false;
  assert.match((await request('POST', path + '/repository/check')).body.message, /cannot push/);
  await save({ repository: 'acme/missing' });
  assert.match((await request('POST', path + '/repository/check')).body.message, /could not find acme\/missing/);
});

test('publishing opens one pull request per article, and later changes join it until it is merged', { timeout: 90000 }, async t => {
  const { request, path, article, created, github, settled, approveAndPublish } = await start(t);
  await request('PUT', '/github-connection', { token });
  await request('PATCH', path + '/site', { articleAddress: 'https://slotwise.example.com/blog/{slug}' });
  await request('PATCH', path + '/repository', { repository: 'acme/website', folder: 'content/blog' });

  await approveAndPublish(created.contentHash);
  let syncs = await settled(finished(1));
  assert.equal(syncs[0].state, 'opened', syncs[0].error);
  assert.equal(syncs[0].path, 'content/blog/how-to-cut-no-shows-at-a-salon.md');
  assert.equal(github.pulls.length, 1);
  const [first] = github.pulls;
  assert.deepEqual([first.title, first.base.ref, first.grant], ['Publish "How to cut no-shows at a salon"', 'main', undefined]);
  assert.match(first.head.ref, /^pinler\/how-to-cut-no-shows-at-a-salon-[0-9a-f]{8}$/);
  assert.equal(syncs[0].pullRequestUrl, first.html_url);
  assert.equal(syncs[0].previousPath, null);
  const file = github.branches.get(first.head.ref).get('content/blog/how-to-cut-no-shows-at-a-salon.md');
  assert.match(file, /^---\ntitle: "How to cut no-shows at a salon"\ndescription: "Why salon clients/);
  assert.match(file, /\ncanonical_url: "https:\/\/slotwise.example.com\/blog\/how-to-cut-no-shows-at-a-salon"\n---\n\nSalon no-shows/);
  assert.equal(github.branches.get('main').has('content/blog/how-to-cut-no-shows-at-a-salon.md'), false);

  // A new version while the pull request is open goes to the same branch and the same pull request.
  const edited = (await request('PATCH', article, { revision: 1, slug: 'salon-no-shows', markdown: body + '\n\nOne more line.' })).body;
  await approveAndPublish(edited.contentHash);
  syncs = await settled(finished(2));
  assert.equal(syncs[0].state, 'opened', syncs[0].error);
  assert.equal(github.pulls.length, 1);
  const branch = github.branches.get(first.head.ref);
  assert.equal(branch.has('content/blog/how-to-cut-no-shows-at-a-salon.md'), false);
  assert.match(branch.get('content/blog/salon-no-shows.md'), /One more line\.\n$/);
  assert.equal(syncs[0].previousPath, 'content/blog/how-to-cut-no-shows-at-a-salon.md');

  // Sent again after its pull request was merged, a sync opens a new one instead of writing to the merged branch.
  github.merge(first.number);
  const date = /\ndate: "(.+)"\n/.exec(github.branches.get('main').get('content/blog/salon-no-shows.md'))[1];
  await request('PATCH', path + '/site', { articleAddress: 'https://slotwise.example.com/articles/{slug}' });
  await request('POST', path + '/repository-syncs/' + syncs[0].id + '/retry');
  syncs = await settled(finished(2));
  assert.equal(syncs[0].state, 'opened', syncs[0].error);
  assert.equal(github.pulls.length, 2);
  assert.notEqual(github.pulls[1].head.ref, first.head.ref);
  assert.equal(syncs[0].pullRequestNumber, github.pulls[1].number);
  assert.equal(syncs[0].previousPath, null);
  assert.match(github.branches.get(github.pulls[1].head.ref).get('content/blog/salon-no-shows.md'),
    /\ncanonical_url: "https:\/\/slotwise.example.com\/articles\/salon-no-shows"\n/);

  // The next version joins that open pull request and keeps the date the site already shows.
  const third = (await request('PATCH', article, { revision: 2, markdown: body + '\n\nTwo more lines.' })).body;
  await approveAndPublish(third.contentHash);
  syncs = await settled(finished(3));
  assert.equal(syncs[0].state, 'opened', syncs[0].error);
  assert.equal(github.pulls.length, 2);
  const updated = github.branches.get(github.pulls[1].head.ref).get('content/blog/salon-no-shows.md');
  assert.ok(updated.includes('\ndate: "' + date + '"\nupdated: "'), updated.slice(0, 300));

  // Unpublishing while that pull request is open turns it into one that removes the file, and its title says so.
  await request('POST', article + '/unpublish');
  syncs = await settled(finished(4));
  assert.equal(syncs[0].state, 'opened', syncs[0].error);
  assert.equal(github.pulls.length, 2);
  assert.equal(github.pulls[1].title, 'Remove "How to cut no-shows at a salon"');
  assert.equal(github.branches.get(github.pulls[1].head.ref).has('content/blog/salon-no-shows.md'), false);
  assert.equal(syncs[0].previousPath, 'content/blog/salon-no-shows.md');
  await request('POST', article + '/publish', { contentHash: third.contentHash });
  syncs = await settled(finished(5));
  assert.equal(github.pulls[1].title, 'Publish "How to cut no-shows at a salon"');
  assert.match(github.branches.get(github.pulls[1].head.ref).get('content/blog/salon-no-shows.md'), /Two more lines\.\n$/);

  // Unpublishing removes the file in its own pull request once the open one is merged.
  github.merge(github.pulls[1].number);
  await request('POST', article + '/unpublish');
  syncs = await settled(finished(6));
  assert.equal(syncs[0].state, 'opened', syncs[0].error);
  assert.equal(github.pulls[2].title, 'Remove "How to cut no-shows at a salon"');
  assert.equal(github.branches.get(github.pulls[2].head.ref).has('content/blog/salon-no-shows.md'), false);
  assert.equal(github.branches.get('main').get('content/blog/about.md'), '# About\n');
});

test('a change joins a pull request only while it is open on the branch the site builds from', { timeout: 90000 }, async t => {
  const { request, path, article, created, github, settled, approveAndPublish } = await start(t);
  const file = 'content/blog/how-to-cut-no-shows-at-a-salon.md';
  await request('PUT', '/github-connection', { token });
  await request('PATCH', path + '/repository', { repository: 'acme/website', folder: 'content/blog' });
  await approveAndPublish(created.contentHash);
  let syncs = await settled(finished(1));
  assert.equal(syncs[0].state, 'opened', syncs[0].error);

  // The site moves to another branch while the first pull request is still open on main: the next change opens its own.
  github.branches.set('release', new Map(github.branches.get('main')));
  await request('PATCH', path + '/repository', { branch: 'release' });
  const second = (await request('PATCH', article, { revision: 1, markdown: body + '\n\nOne more line.' })).body;
  await approveAndPublish(second.contentHash);
  syncs = await settled(finished(2));
  assert.equal(syncs[0].state, 'opened', syncs[0].error);
  assert.equal(github.pulls.length, 2);
  assert.equal(github.pulls[1].base.ref, 'release');
  assert.match(github.branches.get(github.pulls[1].head.ref).get(file), /One more line\.\n$/);

  // A write that fails leaves the sync waiting on the branch it joined. Once that pull request is merged, the next
  // attempt opens a new one instead of writing to the merged branch.
  github.state.failWrites = 1;
  const third = (await request('PATCH', article, { revision: 2, markdown: body + '\n\nTwo more lines.' })).body;
  await approveAndPublish(third.contentHash);
  syncs = await settled(list => list.length === 3 && list[0].state === 'queued' && list[0].attempts === 1);
  assert.equal(syncs[0].branch, github.pulls[1].head.ref);
  github.merge(github.pulls[1].number);
  await request('POST', path + '/repository-syncs/' + syncs[0].id + '/retry');
  syncs = await settled(finished(3));
  assert.equal(syncs[0].state, 'opened', syncs[0].error);
  assert.equal(github.pulls.length, 3);
  assert.equal(github.pulls[2].base.ref, 'release');
  assert.notEqual(github.pulls[2].head.ref, github.pulls[1].head.ref);
  assert.equal(syncs[0].pullRequestNumber, github.pulls[2].number);
  assert.match(github.branches.get(github.pulls[2].head.ref).get(file), /Two more lines\.\n$/);
  assert.match(github.branches.get('release').get(file), /One more line\.\n$/);
});

test('setting, changing and removing a mini-tool reaches the repository file', { timeout: 90000 }, async t => {
  const { request, path, article, github, settled, approveAndPublish } = await start(t);
  await request('PUT', '/github-connection', { token });
  await request('PATCH', path + '/repository', { repository: 'acme/website', folder: 'content/blog' });
  const file = 'content/blog/how-to-cut-no-shows-at-a-salon.md';
  const written = () => github.branches.get(github.pulls[0].head.ref).get(file);
  const calculator = '<p id="o"></p>\n\n<script>o.textContent = "Lost: " + 4 * 35;</script>';

  const set = (await request('PUT', article + '/tool', { revision: 1, title: 'No-show cost calculator', html: calculator,
    height: 400 })).body;
  await approveAndPublish(set.contentHash);
  let syncs = await settled(finished(1));
  assert.equal(syncs[0].state, 'opened', syncs[0].error);
  assert.match(written(), /\ntool_title: "No-show cost calculator"\ntool_height: 400\n---\n\nSalon no-shows cost a chair a full slot\.\n\n<figure class="pinler-tool"><iframe sandbox="allow-scripts" srcdoc="&lt;!doctype html&gt;[^\n]*&lt;p id=&quot;o&quot;&gt;&lt;\/p&gt;&#10;&#10;&lt;script&gt;/);
  assert.match(written(), / title="No-show cost calculator" width="100%" height="400" loading="lazy" referrerpolicy="no-referrer"><\/iframe><\/figure>\n\n## Reminders\n/);

  const changed = (await request('PUT', article + '/tool', { revision: 2, title: 'Empty chair calculator', html: calculator,
    height: 400 })).body;
  await approveAndPublish(changed.contentHash);
  syncs = await settled(finished(2));
  assert.equal(syncs[0].state, 'opened', syncs[0].error);
  assert.equal(github.pulls.length, 1);
  assert.match(written(), /\ntool_title: "Empty chair calculator"\n/);
  assert.match(written(), / title="Empty chair calculator" /);

  const removed = (await request('DELETE', article + '/tool?revision=3')).body;
  await approveAndPublish(removed.contentHash);
  syncs = await settled(finished(3));
  assert.equal(syncs[0].state, 'opened', syncs[0].error);
  assert.doesNotMatch(written(), /tool_|pinler-tool/);
  assert.match(written(), /\n---\n\nSalon no-shows cost a chair a full slot\.\n\n## Reminders\n/);
});

test('an article never removes or overwrites a file another article published', { timeout: 120000 }, async t => {
  const { request, path, article, created, github, settled, approveAndPublish } = await start(t);
  await request('PUT', '/github-connection', { token });
  await request('PATCH', path + '/repository', { repository: 'acme/website', folder: 'content/blog' });
  const main = () => github.branches.get('main');
  await approveAndPublish(created.contentHash);
  await settled(finished(1));
  github.merge(github.pulls[0].number);
  const date = /\ndate: "(.+)"\n/.exec(main().get('content/blog/how-to-cut-no-shows-at-a-salon.md'))[1];
  const moved = (await request('PATCH', article, { revision: 1, slug: 'salon-reminders' })).body;
  await approveAndPublish(moved.contentHash);
  await settled(finished(2));
  github.merge(github.pulls[1].number);
  assert.equal(main().has('content/blog/how-to-cut-no-shows-at-a-salon.md'), false);
  // The new slug keeps the date the site already showed for the article.
  const reminders = main().get('content/blog/salon-reminders.md');
  assert.ok(reminders.includes('\ndate: "' + date + '"\nupdated: "'), reminders.slice(0, 300));

  // A second article takes the slug the first one gave up.
  const added = await request('POST', path + '/headlines', { headlines: [{ headline: 'Deposits salon clients accept',
    keyword: 'salon deposits' }] });
  const second = (await request('POST', path + '/headlines/' + added.body.inserted[0].id + '/article',
    { metaDescription: meta, markdown: body })).body;
  const secondPath = path + '/articles/' + second.id;
  const renamed = (await request('PATCH', secondPath, { revision: 1, slug: 'how-to-cut-no-shows-at-a-salon' })).body;
  await request('POST', secondPath + '/approve', { contentHash: renamed.contentHash });
  await request('POST', secondPath + '/publish', { contentHash: renamed.contentHash });
  let syncs = await settled(finished(3));
  assert.equal(syncs[0].state, 'opened', syncs[0].error);
  github.merge(github.pulls[2].number);
  assert.match(main().get('content/blog/how-to-cut-no-shows-at-a-salon.md'), /title: "Deposits salon clients accept"/);

  // The first article changes again: its pull request leaves the second article's file in place.
  const third = (await request('PATCH', article, { revision: 2, markdown: body + '\n\nOne more line.' })).body;
  await approveAndPublish(third.contentHash);
  syncs = await settled(finished(4));
  assert.equal(syncs[0].state, 'opened', syncs[0].error);
  assert.equal(syncs[0].previousPath, null);
  const branch = github.branches.get(github.pulls[3].head.ref);
  assert.match(branch.get('content/blog/how-to-cut-no-shows-at-a-salon.md'), /title: "Deposits salon clients accept"/);

  // The second article cannot take over the file the first one still has live.
  await request('PATCH', article, { revision: 3, slug: 'salon-reminders-guide' });
  const taking = (await request('PATCH', secondPath, { revision: 2, slug: 'salon-reminders' })).body;
  await request('POST', secondPath + '/approve', { contentHash: taking.contentHash });
  await request('POST', secondPath + '/publish', { contentHash: taking.contentHash });
  syncs = await settled(finished(5));
  assert.equal(syncs[0].state, 'failed');
  assert.match(syncs[0].error, /holds another article Pinler published/);
});

test('a file someone else changed is left alone, and a refused account is not retried', { timeout: 90000 }, async t => {
  const { request, beta, path, created, github, settled, approveAndPublish } = await start(t);
  await request('PUT', '/github-connection', { token });
  await request('PATCH', path + '/repository', { repository: 'acme/website', folder: 'content/blog' });
  github.branches.get('main').set('content/blog/how-to-cut-no-shows-at-a-salon.md', '# Written by hand\n');
  await approveAndPublish(created.contentHash);
  let syncs = await settled(finished(1));
  assert.equal(syncs[0].state, 'failed');
  assert.match(syncs[0].error, /was changed outside Pinler/);
  assert.equal(github.pulls.length, 0);
  assert.equal((await request('POST', path + '/repository-syncs/' + syncs[0].id + '/retry', undefined, beta)).status, 404);

  github.branches.get('main').delete('content/blog/how-to-cut-no-shows-at-a-salon.md');
  github.state.canPush = false;
  const retried = await request('POST', path + '/repository-syncs/' + syncs[0].id + '/retry');
  assert.deepEqual([retried.status, retried.body.state, retried.body.attempts], [200, 'queued', 0]);
  syncs = await settled(list => list[0].state === 'failed' && list[0].attempts === 1);
  assert.match(syncs[0].error, /cannot push to acme\/website/);

  github.state.canPush = true;
  await request('POST', path + '/repository-syncs/' + syncs[0].id + '/retry');
  syncs = await settled(finished(1));
  assert.equal(syncs[0].state, 'opened', syncs[0].error);

  // Sent again after the repository changed, a sync leaves the branch and pull request of the old one behind.
  await request('PATCH', path + '/repository', { repository: 'acme/website-next' });
  const moved = (await request('POST', path + '/repository-syncs/' + syncs[0].id + '/retry')).body;
  assert.deepEqual([moved.repository, moved.branch, moved.pullRequestNumber, moved.pullRequestUrl],
    ['acme/website-next', null, null, null]);

  await request('PATCH', path + '/repository', { enabled: false });
  const off = await request('POST', path + '/repository-syncs/' + syncs[0].id + '/retry');
  assert.equal(off.status, 409);
});

test('a waiting sync moved to another repository leaves the branch of the old one behind', { timeout: 60000 }, async t => {
  const { request, path, article, created, github, settled, approveAndPublish } = await start(t);
  await request('PUT', '/github-connection', { token });
  await request('PATCH', path + '/repository', { repository: 'acme/website', folder: 'content/blog' });
  github.state.failWrites = 1;
  await approveAndPublish(created.contentHash);
  let syncs = await settled(list => list.length === 1 && list[0].state === 'queued' && list[0].attempts === 1);
  assert.match(syncs[0].branch, /^pinler\//);

  await request('PATCH', path + '/repository', { repository: 'acme/website-next' });
  await request('POST', article + '/unpublish');
  syncs = (await request('GET', path + '/repository-syncs')).body;
  assert.deepEqual([syncs.length, syncs[0].repository, syncs[0].branch, syncs[0].pullRequestNumber],
    [1, 'acme/website-next', null, null]);
});

// Replicas claim in transactions that cannot see each other before they commit, which only a server database shows.
test('two replicas never start syncs of the same article at once', { timeout: 60000,
  skip: !acceptanceDatabase && 'set PINLER_TEST_DATABASE_URL to a throwaway PostgreSQL database' }, async t => {
  const { app, request, path, created, approveAndPublish } = await start(t, acceptanceDatabase);
  await app.get(ContentRepositoryPublisher).beforeApplicationShutdown();
  await request('PUT', '/github-connection', { token });
  await request('PATCH', path + '/repository', { repository: 'acme/website', folder: 'content/blog' });
  await approveAndPublish(created.contentHash);
  const client = new pg.Client({ connectionString: acceptanceDatabase });
  await client.connect();
  const { rows: [first] } = await client.query('select id from content_repository_syncs where article_id = $1', [created.id]);
  await client.query('insert into content_repository_syncs (project_id, article_id, event, path, repository) '
    + 'select project_id, article_id, event, path, repository from content_repository_syncs where id = $1', [first.id]);
  // The first claim keeps its transaction open for a second after it marks its sync as sending, like a slow replica.
  await client.query('create or replace function pinler_test_slow_claim() returns trigger language plpgsql as '
    + '$$ begin perform pg_sleep(1); return new; end $$');
  await client.query('create trigger pinler_test_slow_claim after update on content_repository_syncs for each row '
    + 'when (new.id = \'' + first.id + '\' and new.state = \'sending\') execute function pinler_test_slow_claim()');
  t.after(async () => {
    await client.query('drop trigger if exists pinler_test_slow_claim on content_repository_syncs');
    // A later run claims from the same database, so nothing of this one stays queued.
    await client.query('update content_repository_syncs set state = \'failed\', lease = null where article_id = $1', [created.id]);
    await client.end();
  });

  const syncs = app.get(ContentRepositorySyncService);
  const slow = syncs.claim();
  await delay(200);
  const second = await syncs.claim();
  const claimed = await slow;
  assert.equal(claimed?.sync.id, first.id);
  assert.equal(second, undefined);
});
