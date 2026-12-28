// SPDX-License-Identifier: Apache-2.0
// The committed route rules hold against the ledger of the old code, without the old code at hand.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { readCsv } from './csv.mjs';
import { marks, rulesFile } from './route-rules.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const rules = JSON.parse(await readFile(rulesFile, 'utf8')).operations;
const ledger = await readCsv(join(root, 'port', 'operations.csv'));

// What the column `access` of the ledger says about one operation, in the form of the file.
function ledgerSays(access) {
  const found = (pattern) => access.match(pattern)?.[1] ?? null;
  return {
    guard: found(/UseGuards\((\w+)\)/),
    integration_access: found(/IntegrationAccess\('(\w+)'\)/),
    account_required: found(/AccountRequired\('([^']*)'\)/),
    open_to_viewers: access.includes('OpenToViewers(true)'),
    owners_only: access.includes('OwnersOnly(true)'),
    demo_unavailable: access.includes('DemoUnavailable('),
  };
}

function fileSays(rule) {
  return {
    guard: rule.guard,
    integration_access: rule.integration_access,
    account_required: rule.account_required?.value ?? null,
    open_to_viewers: rule.open_to_viewers,
    owners_only: rule.owners_only,
    demo_unavailable: rule.demo_unavailable !== null,
  };
}

// How often a mark is written in the old code: once per route that carries it, once per group that carries it.
function uses(mark) {
  const values = Object.values(rules).map((rule) => ({ group: rule.group, set: rule[mark.field] }));
  const onRoutes = values.filter(({ set }) => set !== null && set !== false && set.on !== 'group');
  const groups = new Set(values.filter(({ set }) => set?.on === 'group').map(({ group }) => group));
  return onRoutes.length + groups.size;
}

test('every operation of the ledger has its rule, in the same order, and nothing else', () => {
  const named = ledger.map((row) => [row.method + ' ' + row.path, row.operation]);
  const ruled = Object.entries(rules).map(([name, rule]) => [name, rule.operation]);
  assert.equal(named.length, 283);
  assert.deepEqual(ruled, named);
});

test('the marks are written as often as in the old code', () => {
  const written = Object.fromEntries(marks.map((mark) => [mark.name, uses(mark)]));
  const old = { IntegrationAccess: 41, AccountRequired: 27, OpenToViewers: 9, OwnersOnly: 6, DemoUnavailable: 42 };
  assert.deepEqual(written, old);
});

test('each rule says what the ledger says about its operation', () => {
  for (const row of ledger) {
    const name = row.method + ' ' + row.path;
    assert.deepEqual(fileSays(rules[name]), ledgerSays(row.access), name);
  }
});

test('no operation is open to integration keys and for owners only', () => {
  const both = Object.keys(rules).filter((name) => rules[name].integration_access && rules[name].owners_only);
  assert.deepEqual(both, []);
});

test('a key scope is read or research, and a mark on a group is one the old guard read there', () => {
  const scopes = new Set(Object.values(rules).map((rule) => rule.integration_access));
  assert.deepEqual([...scopes].sort(), ['read', 'research', null].sort());
  const onGroups = new Set(Object.values(rules).flatMap((rule) =>
    marks.filter((mark) => rule[mark.field]?.on === 'group').map((mark) => mark.name)));
  const readOnGroups = marks.filter((mark) => mark.group).map((mark) => mark.name);
  assert.ok([...onGroups].every((name) => readOnGroups.includes(name)), [...onGroups].join(', '));
});

test('the guard that ran is the tenant guard, the guard of the free tools, or none', () => {
  const guards = new Set(Object.values(rules).map((rule) => rule.guard));
  assert.deepEqual([...guards].sort(), ['PublicToolCaller', 'TenantGuard', null].sort());
});
