import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { GitHubReader } from '../dist/github-reader.js';

function githubFixture() {
  const calls = [];
  const server = createServer((request, response) => {
    const url = new URL(request.url, 'http://fixture');
    calls.push(url.pathname + url.search);
    const send = (status, body, headers = {}) => {
      response.writeHead(status, { 'content-type': 'application/json', ...headers });
      response.end(JSON.stringify(body));
    };
    if (url.pathname === '/repos/acme/busy') return send(200, { default_branch: 'main', stargazers_count: 9 });
    if (url.pathname === '/repos/acme/busy/releases') {
      const pages = 'http://127.0.0.1:' + server.address().port + '/repositories/7/releases?per_page=100&page=';
      const page = url.searchParams.get('page') ?? '1';
      if (page === '1') {
        const newest = Array.from({ length: 100 }, () => ({ published_at: '2026-11-01T00:00:00Z' }));
        return send(200, newest, { link: '<' + pages + '2>; rel="next", <' + pages + '3>; rel="last"' });
      }
      if (page === '3') return send(200, [{ published_at: '2024-05-01T00:00:00Z' }, { published_at: '2024-01-15T00:00:00Z' }]);
    }
    if (url.pathname === '/repos/acme/busy/pulls/7') {
      return send(200, { html_url: 'https://github.com/acme/busy/pull/7', state: 'closed', merged_at: '2026-12-05T10:00:00Z',
        user: { login: 'maker' } });
    }
    if (url.pathname === '/repos/acme/busy/pulls/7/reviews') {
      return send(200, [{ user: { login: 'keeper' }, state: 'APPROVED', submitted_at: '2026-12-04T10:00:00Z' }]);
    }
    if (url.pathname === '/repos/acme/busy/issues/7/comments') {
      const pages = 'http://127.0.0.1:' + server.address().port + '/repositories/7/issues/7/comments?per_page=100&page=';
      if (url.searchParams.get('page') === '2') {
        return send(200, [{ user: { login: 'keeper', type: 'User' }, created_at: '2026-12-04T09:00:00Z',
          html_url: 'https://github.com/acme/busy/pull/7#issuecomment-2' }]);
      }
      return send(200, [{ user: { login: 'ci', type: 'Bot' }, created_at: '2026-12-01T09:00:00Z',
        html_url: 'https://github.com/acme/busy/pull/7#issuecomment-1' }], { link: '<' + pages + '2>; rel="last"' });
    }
    if (url.pathname === '/repos/acme/huge') return send(200, { default_branch: 'main', padding: 'x'.repeat(11_000_000) });
    if (url.pathname === '/repos/acme/declared') {
      response.writeHead(200, { 'content-type': 'application/json', 'content-length': '20000000' });
      return response.write('{');
    }
    send(404, { message: 'Not Found' });
  });
  return { server, calls };
}

test('the GitHub reader finds the oldest release and stays inside the repository', async t => {
  const github = githubFixture();
  await new Promise(resolve => github.server.listen(0, '127.0.0.1', resolve));
  process.env.PINLER_GITHUB_API_URL = 'http://127.0.0.1:' + github.server.address().port;
  delete process.env.PINLER_GITHUB_READ_TOKEN;
  t.after(() => {
    github.server.close();
    delete process.env.PINLER_GITHUB_API_URL;
  });
  const reader = new GitHubReader();

  const facts = await reader.facts('acme/busy');
  assert.deepEqual([facts.releaseCount, facts.firstReleaseAt], [202, '2024-01-15T00:00:00Z']);
  assert.ok(github.calls.includes('/repos/acme/busy/releases?per_page=100&page=3'));

  const before = github.calls.length;
  for (const path of ['data/../../secrets', './README.md', 'a//b', '']) {
    await assert.rejects(reader.file('acme/busy', path), /file path is not valid/, path);
    await assert.rejects(reader.exists('acme/busy', path), /file path is not valid/, path);
  }
  assert.equal(github.calls.length, before);
});

test('the GitHub reader reads a sent pull request with its reviews and latest comments', async t => {
  const github = githubFixture();
  await new Promise(resolve => github.server.listen(0, '127.0.0.1', resolve));
  process.env.PINLER_GITHUB_API_URL = 'http://127.0.0.1:' + github.server.address().port;
  t.after(() => {
    github.server.close();
    delete process.env.PINLER_GITHUB_API_URL;
  });
  const reader = new GitHubReader();
  const thread = await reader.thread('acme/busy', 'pull-request', 7);
  assert.deepEqual([thread.open, thread.merged, thread.author], [false, true, 'maker']);
  assert.deepEqual(thread.reviews, [{ login: 'keeper', state: 'APPROVED', submittedAt: '2026-12-04T10:00:00Z' }]);
  assert.deepEqual(thread.comments, [{ login: 'keeper', bot: false, createdAt: '2026-12-04T09:00:00Z',
    url: 'https://github.com/acme/busy/pull/7#issuecomment-2' }]);
  assert.equal(await reader.thread('acme/busy', 'issue', 8), null);
});

test('the GitHub reader stops reading an answer past 10 MB', async t => {
  const github = githubFixture();
  await new Promise(resolve => github.server.listen(0, '127.0.0.1', resolve));
  process.env.PINLER_GITHUB_API_URL = 'http://127.0.0.1:' + github.server.address().port;
  t.after(() => {
    github.server.closeAllConnections();
    github.server.close();
    delete process.env.PINLER_GITHUB_API_URL;
  });
  const reader = new GitHubReader();
  await assert.rejects(reader.repository('acme/huge'), /more than 10 MB/);
  await assert.rejects(reader.repository('acme/declared'), /more than 10 MB/);
  assert.equal((await reader.repository('acme/busy')).default_branch, 'main');
});
