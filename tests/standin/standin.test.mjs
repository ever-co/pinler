// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { connect } from 'node:net';
import test from 'node:test';
import { ExchangeBook, parseExchange } from './src/exchanges.mjs';
import { addressHeader, startStandIn } from './src/server.mjs';

async function withStandIn(document, use) {
  const standIn = await startStandIn();
  const call = (url, init = {}) => fetch(standIn.origin, { redirect: 'manual', ...init,
    headers: { ...init.headers, [addressHeader]: url } });
  try {
    standIn.book.add(document, import.meta.dirname);
    await use({ standIn, call });
  } finally {
    await standIn.close();
  }
}

const page = (name, url, extra = {}) => ({ name, request: { url }, answer: { text: name }, ...extra });

test('an exchange answers with its status, headers and json', async () => {
  const exchange = { name: 'created', request: { method: 'POST', url: 'https://api.example.com/things' },
    answer: { status: 201, headers: { 'x-total': '7' }, json: { id: 7 } } };
  await withStandIn({ exchanges: [exchange] }, async ({ call }) => {
    const response = await call('https://api.example.com/things', { method: 'POST', body: '{}' });
    assert.equal(response.status, 201);
    assert.equal(response.headers.get('x-total'), '7');
    assert.deepEqual(await response.json(), { id: 7 });
  });
});

test('query, headers, body and bodyIncludes narrow a request, and extra members do not matter', async () => {
  const request = { method: 'POST', url: 'https://api.example.com/search', query: { page: '2' },
    headers: { 'x-kind': 'news' }, body: { filter: { tags: ['a', 'b'] } }, bodyIncludes: ['salon'] };
  await withStandIn({ exchanges: [{ name: 'narrow', request, answer: { text: 'found' } }] }, async ({ call }) => {
    const ask = async (query, kind, body) => {
      const init = { method: 'POST', headers: { 'x-kind': kind }, body: JSON.stringify(body) };
      return (await call('https://api.example.com/search?' + query, init)).status;
    };
    const body = { filter: { tags: ['a', 'b'], more: 1 }, text: 'salon' };
    assert.equal(await ask('page=2&size=9', 'news', body), 200);
    assert.equal(await ask('page=3', 'news', body), 501);
    assert.equal(await ask('page=2', 'web', body), 501);
    assert.equal(await ask('page=2', 'news', { ...body, filter: { tags: ['a'] } }), 501);
    assert.equal(await ask('page=2', 'news', { ...body, text: 'barber' }), 501);
  });
});

test('times lets the next exchange answer after the first is used up', async () => {
  const url = 'https://shop.example.com/';
  await withStandIn({ exchanges: [page('first', url, { times: 1 }), page('then', url)] }, async ({ call }) => {
    const answers = [];
    for (let visit = 0; visit < 3; visit += 1) answers.push(await (await call(url)).text());
    assert.deepEqual(answers, ['first', 'then', 'then']);
  });
});

test('after holds an exchange back until another one has answered', async () => {
  const url = 'https://shop.example.com/';
  const exchanges = [page('closed', url, { after: 'the last order' }), page('open', url), page('the last order', url + 'order')];
  await withStandIn({ exchanges }, async ({ call }) => {
    const visit = async (path = '') => (await call(url + path)).text();
    assert.deepEqual([await visit(), await visit('order'), await visit()], ['open', 'the last order', 'closed']);
  });
});

test('a star stands for any part of an address', async () => {
  await withStandIn({ exchanges: [page('repo', 'https://code.example.com/repos/*/readme')] }, async ({ call }) => {
    assert.equal((await call('https://code.example.com/repos/a/b/readme')).status, 200);
    assert.equal((await call('https://code.example.com/repos/a/b/license')).status, 501);
  });
});

test('a gate holds an answer until it is released', async () => {
  const url = 'https://slow.example.com/';
  await withStandIn({ exchanges: [page('held', url, { gate: 'open' })] }, async ({ standIn, call }) => {
    let answered = false;
    const pending = call(url).then((response) => {
      answered = true;
      return response;
    });
    await new Promise((done) => setTimeout(done, 100));
    assert.equal(answered, false);
    await fetch(standIn.origin + '/_standin/gates/open/release', { method: 'POST' });
    assert.equal((await pending).status, 200);
  });
});

test('delayMs answers late', async () => {
  const url = 'https://slow.example.com/';
  await withStandIn({ exchanges: [page('late', url, { delayMs: 150 })] }, async ({ call }) => {
    const started = performance.now();
    assert.equal((await call(url)).status, 200);
    assert.ok(performance.now() - started >= 140);
  });
});

test('an unknown request answers 501 with what is known, and the received list names it', async () => {
  await withStandIn({ exchanges: [page('home', 'https://known.example.com/')] }, async ({ standIn, call }) => {
    const response = await call('https://unknown.example.com/a');
    assert.equal(response.status, 501);
    const answer = await response.json();
    assert.match(answer.message, /GET https:\/\/unknown\.example\.com\/a$/);
    assert.deepEqual(answer.known, ['home: GET https://known.example.com/']);
    await call('https://known.example.com/');
    const unknown = await (await fetch(standIn.origin + '/_standin/unknown')).json();
    assert.deepEqual(unknown.map((entry) => entry.url), ['https://unknown.example.com/a']);
    assert.deepEqual(standIn.received.map((entry) => entry.exchange), [null, 'home']);
  });
});

test('the code host keeps branches, files and pull requests, and refuses a stale change', async () => {
  const codeHost = { origin: 'https://code.example.com', login: 'maker',
    repositories: { 'maker/site': { files: { 'README.md': 'Hello' } }, 'other/list': { canPush: false } } };
  await withStandIn({ codeHost }, async ({ standIn, call }) => {
    const ask = async (method, path, body, token = 'made-up') => {
      const headers = token ? { authorization: 'Bearer ' + token } : {};
      const response = await call('https://code.example.com' + path, { method, headers, body: body && JSON.stringify(body) });
      return { status: response.status, body: await response.json() };
    };
    assert.equal((await ask('GET', '/user', undefined, null)).status, 401);
    assert.equal((await ask('GET', '/user')).body.login, 'maker');
    const { sha } = (await ask('GET', '/repos/maker/site/branches/main')).body.commit;
    assert.equal((await ask('POST', '/repos/maker/site/git/refs', { ref: 'refs/heads/new/post', sha })).status, 201);
    assert.equal((await ask('POST', '/repos/maker/site/git/refs', { ref: 'refs/heads/new/post', sha })).status, 422);
    const file = '/repos/maker/site/contents/posts/a.md';
    const content = Buffer.from('First').toString('base64');
    const created = await ask('PUT', file, { branch: 'new/post', content });
    assert.equal(created.status, 201);
    assert.equal((await ask('PUT', file, { branch: 'new/post', content, sha: 'old' })).status, 409);
    assert.equal((await ask('PUT', file, { branch: 'new/post', content, sha: created.body.content.sha })).status, 200);
    assert.equal((await ask('GET', file)).status, 404);
    const read = await ask('GET', file + '?ref=new/post');
    assert.equal(Buffer.from(read.body.content, 'base64').toString(), 'First');
    assert.deepEqual([read.body.type, read.body.size], ['file', 5]);
    const pull = await ask('POST', '/repos/maker/site/pulls', { title: 'Post', body: '', head: 'new/post', base: 'main' });
    assert.equal(pull.body.html_url, 'https://github.com/maker/site/pull/1');
    assert.equal((await ask('GET', '/repos/maker/site/pulls?head=maker:new/post')).body.length, 1);
    assert.equal((await ask('GET', '/repos/maker/site/pulls?head=maker:other')).body.length, 0);
    assert.equal((await ask('PUT', '/repos/other/list/contents/a.md', { content })).status, 403);
    assert.equal((await ask('GET', '/repos/maker/unknown')).status, 501);
    assert.equal((await ask('GET', '/repos/maker/site/releases')).status, 200);
    assert.equal((await ask('GET', '/repos/maker/site/labels')).status, 501);
    assert.equal(standIn.received.filter((entry) => entry.exchange === null).length, 2);
  });
});

test('the code host opens a pull request from a fork, and shows what its readers answered', async () => {
  const comment = { user: { login: 'keeper', type: 'User' }, created_at: '2026-12-01T09:00:00Z', html_url: 'https://code.example.com/c/1' };
  const codeHost = { origin: 'https://code.example.com', login: 'maker', repositories: {
    'keeper/list': { canPush: false, files: { 'README.md': '# List' }, facts: { stargazers_count: 42 },
      pulls: [{ number: 7, title: 'Add Slotwise', comments: [comment] }, { number: 8, title: 'Add Other', state: 'closed', merged: true }] },
    'keeper/closed': { canPush: false, refusesForks: true } } };
  await withStandIn({ codeHost }, async ({ call }) => {
    const ask = async (method, path, body) => {
      const response = await call('https://code.example.com' + path, { method, headers: { authorization: 'Bearer made-up' },
        body: body && JSON.stringify(body) });
      return { status: response.status, body: await response.json() };
    };
    assert.equal((await ask('GET', '/repos/keeper/list')).body.stargazers_count, 42);
    assert.equal((await ask('POST', '/repos/keeper/list/forks')).body.full_name, 'maker/list');
    const { sha } = (await ask('GET', '/repos/keeper/list/branches/main')).body.commit;
    assert.equal((await ask('POST', '/repos/maker/list/git/refs', { ref: 'refs/heads/add', sha })).status, 201);
    const pull = { title: 'Add it', body: '', base: 'main' };
    assert.equal((await ask('POST', '/repos/keeper/list/pulls', { ...pull, head: 'maker:missing' })).status, 422);
    assert.equal((await ask('POST', '/repos/keeper/list/pulls', { ...pull, head: 'maker:add' })).body.user.login, 'maker');
    assert.deepEqual((await ask('GET', '/repos/keeper/list/issues/7/comments')).body, [comment]);
    assert.deepEqual((await ask('GET', '/repos/keeper/list/pulls/7/reviews')).body, []);
    assert.notEqual((await ask('GET', '/repos/keeper/list/pulls/8')).body.merged_at, null);
    const found = await ask('GET', '/search/issues?q=' + encodeURIComponent('repo:keeper/list is:pr "slotwise"'));
    assert.deepEqual(found.body.items.map((item) => item.title), ['Add Slotwise']);
    assert.equal((await ask('POST', '/repos/keeper/closed/forks')).status, 403);
    assert.equal((await ask('PUT', '/repos/keeper/list/contents/a.md', { content: '' })).status, 403);
  });
});

test('a misspelled member, two bodies and a wrong count are refused by name', () => {
  const good = page('x', 'https://a.example.com/');
  assert.throws(() => parseExchange({ ...good, time: 1 }), /"x" has the unknown member "time"/);
  assert.throws(() => parseExchange({ ...good, answer: { text: 'a', json: {} } }), /more than one/);
  assert.throws(() => parseExchange({ ...good, times: 0 }), /whole number of 1 or more/);
});

test('an exchange that waits for an unknown name is refused when the files are loaded', async () => {
  const book = new ExchangeBook();
  book.add({ exchanges: [page('closed', 'https://shop.example.com/', { after: 'the last order' })] }, '.');
  await assert.rejects(book.load([]), /"closed" waits for "the last order"/);
});

test('the mailbox keeps sender, receivers and readable text', async () => {
  const standIn = await startStandIn();
  try {
    const socket = connect(Number(new URL(standIn.mailUrl).port), '127.0.0.1');
    const lines = ['EHLO test', 'MAIL FROM:<a@example.com>', 'RCPT TO:<b@example.com>', 'DATA', 'Subject: Hi', '',
      'caf=C3=A9 and a long =', 'line', '..dot', '.', 'QUIT'];
    socket.end(lines.join('\r\n') + '\r\n');
    socket.resume();
    await once(socket, 'close');
    const [mail] = await (await fetch(standIn.origin + '/_standin/mail')).json();
    assert.equal(mail.from, 'a@example.com');
    assert.deepEqual(mail.to, ['b@example.com']);
    assert.match(mail.text, /café and a long line\n\.dot$/);
  } finally {
    await standIn.close();
  }
});

test('a Node server loaded with outside.mjs reaches the stand-in only, redirects and text records included', async () => {
  const moved = { name: 'moved', request: { url: 'https://old.example.com/' },
    answer: { status: 301, headers: { location: 'https://new.example.com/' } } };
  const document = { exchanges: [moved, page('arrived', 'https://new.example.com/')],
    dns: { '_check.example.com': ['proof=1'] } };
  await withStandIn(document, async ({ standIn }) => {
    const script = `
      import { lookup } from 'node:dns/promises';
      import dns from 'node:dns';
      const followed = await (await fetch('https://old.example.com/')).text();
      const manual = (await fetch('https://old.example.com/', { redirect: 'manual' })).status;
      const refused = await fetch('https://old.example.com/', { redirect: 'error' }).catch((error) => error.message);
      const [record] = await lookup('old.example.com', { all: true });
      const txt = await dns.promises.resolveTxt('_check.example.com');
      const missing = await dns.promises.resolveTxt('none.example.com').catch((error) => error.code);
      console.log(JSON.stringify({ followed, manual, refused, family: record.family, txt, missing }));`;
    const preload = new URL('./outside.mjs', import.meta.url).href;
    const child = spawn(process.execPath, ['--import', preload, '--input-type=module', '-e', script],
      { env: { ...process.env, PINLER_STANDIN_URL: standIn.origin } });
    let output = '';
    child.stdout.on('data', (chunk) => { output += chunk; });
    child.stderr.pipe(process.stderr);
    await once(child, 'close');
    assert.deepEqual(JSON.parse(output), { followed: 'arrived', manual: 301, refused: 'fetch failed', family: 4,
      txt: [['proof=1']], missing: 'ENOTFOUND' });
  });
});
