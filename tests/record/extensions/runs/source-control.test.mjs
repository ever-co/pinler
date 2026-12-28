// SPDX-License-Identifier: Apache-2.0
// Every sentence the old source-control clients answer (T503): each call of the old GitHub reader and of the old
// account client against a local server that answers a chosen status, a made-up answer missing a member, a page past
// a limit, and an address that cannot be reached. Run under `record-hooks.mjs`; the sentences are the old code's.
import test, { after, before } from 'node:test';
import { createServer } from 'node:http';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const old = (path) => import(pathToFileURL(join(process.env.G22_OLD_CODE, path)).href);
const { GitHubReader } = await old('apps/api/dist/github-reader.js');
const { GitHubAccount } = await old('apps/api/dist/github-account.js');

let answer = { status: 500 };
const server = createServer((request, response) => {
  request.resume();
  request.on('end', () => {
    const headers = { 'content-type': 'application/json', ...answer.headers };
    response.writeHead(answer.status, headers);
    response.end(JSON.stringify(answer.body ?? { message: 'made-up answer' }));
  });
});
let address;
before(async () => {
  await new Promise((done) => server.listen(0, '127.0.0.1', done));
  address = 'http://127.0.0.1:' + server.address().port;
});
after(() => server.close());

const reader = new GitHubReader();
const account = new GitHubAccount();
const token = 'made-up-github-token';
const since = new Date('2026-12-01T00:00:00.000Z');
const readerCalls = [
  ['repository', () => reader.repository('g22-owner/g22-list')],
  ['facts', () => reader.facts('g22-owner/g22-list')],
  ['file', () => reader.file('g22-owner/g22-list', 'README.md')],
  ['head', () => reader.head('g22-owner/g22-list')],
  ['exists', () => reader.exists('g22-owner/g22-list', 'README.md')],
  ['thread', () => reader.thread('g22-owner/g22-list', 'pull', 7)],
  ['mentions', () => reader.mentions('g22-owner/g22-list', 'g22 product')],
];
const accountCalls = [
  ['identify', () => account.identify(token)],
  ['fork', () => account.fork(token, 'g22-owner/g22-list')],
  ['branchHead', () => account.branchHead(token, 'g22-fork/g22-list', 'add-g22')],
  ['ensureBranch', () => account.ensureBranch(token, 'g22-fork/g22-list', 'add-g22', 'a'.repeat(40), 'main')],
  ['readFile', () => account.readFile(token, 'g22-fork/g22-list', 'README.md', 'add-g22')],
  ['writeFile', () => account.writeFile(token, 'g22-fork/g22-list', 'README.md', { branch: 'add-g22', content: 'Made-up list', message: 'Add a product' })],
  ['repository', () => account.repository(token, 'g22-owner/g22-list')],
  ['deleteFile', () => account.deleteFile(token, 'g22-fork/g22-list', 'README.md', { branch: 'add-g22', message: 'Remove', sha: 'b'.repeat(40) })],
  ['pullState', () => account.pullState(token, 'g22-owner/g22-list', 7)],
  ['findPull', () => account.findPull(token, 'g22-owner/g22-list', 'g22-fork:add-g22')],
  ['openPull', () => account.openPull(token, 'g22-owner/g22-list', { title: 'Add a product', body: 'Made-up body', head: 'g22-fork:add-g22', base: 'main' })],
  ['retitlePull', () => account.retitlePull(token, 'g22-owner/g22-list', 7, 'Add a product')],
  ['findIssue', () => account.findIssue(token, 'g22-owner/g22-list', { login: 'g22-user', title: 'Add a product', since })],
  ['openIssue', () => account.openIssue(token, 'g22-owner/g22-list', { title: 'Add a product', body: 'Made-up body' })],
];

const answers = [
  ['answers 401', { status: 401 }],
  ['answers 403', { status: 403 }],
  ['answers 403 with no requests left', { status: 403, headers: { 'x-ratelimit-remaining': '0' } }],
  ['answers 404', { status: 404 }],
  ['answers 409', { status: 409 }],
  ['answers 422', { status: 422 }],
  ['answers 429', { status: 429 }],
  ['answers 500', { status: 500 }],
  ['answers 200 with an empty object', { status: 200, body: {} }],
];

for (const [what, given] of answers) {
  test('the reader, when GitHub ' + what, async () => {
    process.env.PINLER_GITHUB_API_URL = address;
    answer = given;
    for (const [, call] of readerCalls) await call().catch(() => undefined);
  });
  test('the account client, when GitHub ' + what, async () => {
    process.env.PINLER_GITHUB_API_URL = address;
    answer = given;
    for (const [, call] of accountCalls) await call().catch(() => undefined);
  });
}

test('both clients, when GitHub cannot be reached', async () => {
  process.env.PINLER_GITHUB_API_URL = 'http://127.0.0.1:9';
  for (const [, call] of [...readerCalls, ...accountCalls]) await call().catch(() => undefined);
});

test('the reader, for a file over 5 MB and a path that leaves the repository', async () => {
  process.env.PINLER_GITHUB_API_URL = address;
  answer = { status: 200, body: { type: 'file', size: 5 * 1024 * 1024 + 1, sha: 'c'.repeat(40), path: 'README.md' } };
  await reader.file('g22-owner/g22-list', 'README.md').catch(() => undefined);
  await reader.file('g22-owner/g22-list', '../outside.md').catch(() => undefined);
});
