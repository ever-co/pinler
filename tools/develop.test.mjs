// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { developBase, fileAt } from './lib/develop.mjs';

// Made-up authors, so the test needs no settings of the machine.
const author = {
  GIT_AUTHOR_NAME: 'Test',
  GIT_AUTHOR_EMAIL: 'test@example.com',
  GIT_COMMITTER_NAME: 'Test',
  GIT_COMMITTER_EMAIL: 'test@example.com',
};

function repository(t) {
  const root = mkdtempSync(join(tmpdir(), 'pinler-develop-'));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const git = (...options) =>
    execFileSync('git', options, { cwd: root, encoding: 'utf8', env: { ...process.env, ...author } }).trim();
  git('init', '--quiet');
  const commit = (text) => {
    writeFileSync(join(root, 'budget.json'), text);
    git('add', 'budget.json');
    git('commit', '--quiet', '--message', text);
    return git('rev-parse', 'HEAD');
  };
  return { root, git, commit };
}

test('a checkout with one commit and no develop has no base, and says so without failing', (t) => {
  const { root, commit } = repository(t);
  commit('{"a":1}');
  assert.equal(developBase(root), null);
});

test('a check checkout without develop takes the first parent of the checked commit', (t) => {
  const { root, commit } = repository(t);
  const first = commit('{"a":1}');
  commit('{"a":2}');
  assert.equal(developBase(root), first);
  assert.equal(fileAt(root, first, 'budget.json'), '{"a":1}');
  assert.equal(fileAt(root, first, 'missing.json'), null);
});

test('origin/develop comes first, through the merge base', (t) => {
  const { root, git, commit } = repository(t);
  const first = commit('{"a":1}');
  commit('{"a":2}');
  commit('{"a":3}');
  git('update-ref', 'refs/remotes/origin/develop', first);
  assert.equal(developBase(root), first);
});
