import assert from 'node:assert/strict';
import { test } from 'node:test';
import { GitHubStepError } from '../dist/github-account.js';
import { findSent, sendBranch, sendOnGitHub } from '../dist/github-send.js';

const change = {
  destinationId: 'github:example-org/awesome-example', destinationRevision: 1, method: 'github-pull-request', automation: 'automatic',
  repository: 'example-org/awesome-example', base: { branch: 'main', sha: 'blob-1' }, branch: 'pinler/add-pg-bridge',
  file: 'README.md', entry: '- [Pg Bridge](https://github.com/example-org/pg-bridge) - Query PostgreSQL.', line: 6,
  before: null, after: null, section: 'Databases', content: null, pullRequest: { title: 'Add Pg Bridge', body: 'Adds Pg Bridge.' },
  issue: null, form: null, checklist: [],
};
const target = { change, branch: sendBranch(change, '0f1e2d3c-aaaa-bbbb-cccc-000000000000'), requestedAt: new Date('2026-12-07T10:00:00Z') };
const written = { path: 'README.md', content: 'new list', original: 'old list' };

function account(fileOnBranch) {
  const calls = [];
  const record = (name, value) => async (...args) => {
    calls.push([name, ...args.slice(1)]);
    return value;
  };
  return {
    calls,
    fork: record('fork', 'bench-maker/awesome-example'),
    branchHead: record('branchHead', 'commit-1'),
    ensureBranch: record('ensureBranch'),
    readFile: record('readFile', fileOnBranch),
    writeFile: record('writeFile'),
    openPull: record('openPull', { url: 'https://github.com/example-org/awesome-example/pull/9', number: 9 }),
    openIssue: record('openIssue', { url: 'https://github.com/example-org/servers/issues/4', number: 4 }),
    findPull: record('findPull', null),
    findIssue: record('findIssue', null),
  };
}

test('each send writes on a branch of its own', () => {
  assert.equal(target.branch, 'pinler/add-pg-bridge-0f1e2d3c');
  assert.equal(sendBranch({ ...change, branch: null }, 'abcdef12-0000'), 'pinler/add-abcdef12');
});

test('a send writes the approved file on the fork and opens the pull request', async () => {
  const github = account({ sha: 'blob-1', content: 'old list' });
  const receipt = await sendOnGitHub(github, 'token', target, written);
  assert.deepEqual(receipt, { kind: 'pull-request', url: 'https://github.com/example-org/awesome-example/pull/9', number: 9 });
  const write = github.calls.find(call => call[0] === 'writeFile');
  assert.deepEqual(write.slice(1), ['bench-maker/awesome-example', 'README.md',
    { branch: target.branch, content: 'new list', message: 'Add Pg Bridge', sha: 'blob-1' }]);
  const pull = github.calls.find(call => call[0] === 'openPull');
  assert.equal(pull[2].head, 'bench-maker:' + target.branch);
  assert.equal(pull[2].base, 'main');
});

test('a repeated send keeps the file already written', async () => {
  const github = account({ sha: 'blob-2', content: 'new list' });
  await sendOnGitHub(github, 'token', target, written);
  assert.equal(github.calls.some(call => call[0] === 'writeFile'), false);
});

test('a branch that holds another version of the file is left alone', async () => {
  const github = account({ sha: 'blob-3', content: 'someone else changed it' });
  await assert.rejects(sendOnGitHub(github, 'token', target, written),
    error => error instanceof GitHubStepError && error.retry && /list changed/.test(error.message));
  assert.equal(github.calls.some(call => call[0] === 'writeFile'), false);
});

test('an issue is opened on the list, and found again by its title after an interrupted send', async () => {
  const issueChange = { ...change, method: 'github-issue', repository: null, base: null,
    issue: { repository: 'example-org/servers', title: 'Add Pg Bridge', body: 'Query PostgreSQL.', form: null } };
  const github = account(null);
  const receipt = await sendOnGitHub(github, 'token', { ...target, change: issueChange }, null);
  assert.equal(receipt.kind, 'issue');
  await findSent(github, 'token', 'bench-maker', { ...target, change: issueChange });
  const search = github.calls.find(call => call[0] === 'findIssue');
  assert.deepEqual(search.slice(1), ['example-org/servers',
    { login: 'bench-maker', title: 'Add Pg Bridge', since: new Date('2026-12-07T09:59:00Z') }]);
  await findSent(github, 'token', 'bench-maker', target);
  const pull = github.calls.find(call => call[0] === 'findPull');
  assert.deepEqual(pull.slice(1), ['example-org/awesome-example', 'bench-maker:' + target.branch]);
});
