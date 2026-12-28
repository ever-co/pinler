#!/usr/bin/env node
// SPDX-License-Identifier: Apache-2.0
// Keeps the access rules of the old API. An operation the server declares at the method and path of an old one has the
// rules the old guard read there (contracts/auth/route-rules.json): whether a credential is needed, the scope an
// integration key needs, the account a visitor lacks, whether a viewer may change it, whether it is for owners, and
// whether the demo refuses it. An operation the old API did not have is free.
//
//   node tools/check-route-rules.mjs [folder]      checks the repository, or the given folder
//   node tools/check-route-rules.mjs --self-test   planted differences; each one has to be refused
import { existsSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { runGuard } from './lib/guard.mjs';

const rulesFile = 'contracts/auth/route-rules.json';
const apiDocument = 'contracts/openapi/pinler-api.v1.json';
const methods = new Set(['get', 'post', 'put', 'patch', 'delete']);

const readJson = async (file) => JSON.parse(await readFile(file, 'utf8'));
// The document is written with the first operation.
const readDocument = async (file) => (existsSync(file) ? readJson(file) : { paths: {} });

// The old guard that read a credential, and the one of the free tools, where a caller may be nobody.
function credentialOf(guard) {
  if (guard === 'TenantGuard') return 'required';
  if (guard === 'PublicToolCaller') return 'optional';
  return 'not required';
}

function declaredCredential(credential) {
  if (credential === 'required' || credential === 'optional') return credential;
  return 'not required';
}

// The marks as the old guard read them, and as the new rule says them.
function oldMarks(rule) {
  return {
    credential: credentialOf(rule.guard),
    scope: rule.integration_access ?? null,
    account: rule.account_required?.value ?? null,
    viewers: rule.open_to_viewers,
    owners: rule.owners_only,
    demo: rule.demo_unavailable !== null,
  };
}

function newMarks(access) {
  return {
    credential: declaredCredential(access.credential ?? 'required'),
    scope: access.integration_access ?? null,
    account: access.account_required ?? null,
    viewers: access.open_to_viewers ?? false,
    owners: access.audience === 'owners',
    demo: typeof access.demo_unavailable === 'string',
  };
}

const show = (value) => (typeof value === 'string' ? JSON.stringify(value) : String(value));

export async function check(folder) {
  const { operations: old } = await readJson(join(folder, rulesFile));
  const document = await readDocument(join(folder, apiDocument));
  const problems = [];
  let compared = 0;
  let free = 0;
  for (const [path, item] of Object.entries(document.paths ?? {})) {
    for (const [method, operation] of Object.entries(item)) {
      if (!methods.has(method)) continue;
      const where = method.toUpperCase() + ' ' + path;
      const access = operation['x-pinler-policy']?.access;
      if (!access) {
        problems.push(where + ' has no access rule');
        continue;
      }
      const rule = old[where];
      if (!rule) {
        free += 1;
        continue;
      }
      compared += 1;
      const [before, now] = [oldMarks(rule), newMarks(access)];
      for (const mark of Object.keys(before)) {
        if (before[mark] === now[mark]) continue;
        problems.push(`${where}: ${mark} is ${show(now[mark])}, the old guard read ${show(before[mark])}`);
      }
    }
  }
  return { problems, summary: `${compared} operations keep the rules of the old guard, ${free} are new` };
}

const policy = (access) => ({ 'x-pinler-policy': { access } });
const oldRule = (marks) => ({
  operation: 'listWords', group: 'WordsController', guard: 'TenantGuard', integration_access: 'read',
  account_required: null, open_to_viewers: false, owners_only: false, demo_unavailable: null, ...marks,
});
const same = { credential: 'required', integration_access: 'read', audience: 'members', open_to_viewers: false };
const tree = ({ rules = { 'GET /v1/words': oldRule({}) }, paths }) => ({
  [rulesFile]: JSON.stringify({ operations: rules }),
  [apiDocument]: JSON.stringify({ paths }),
});
const words = (access) => ({ '/v1/words': { get: policy(access) } });
const planted = [
  { name: 'the same rules', files: tree({ paths: words(same) }) },
  { name: 'a new operation', files: tree({ paths: { ...words(same), '/v1/letters': { post: policy({}) } } }) },
  { name: 'before the first operation', files: { [rulesFile]: JSON.stringify({ operations: {} }) } },
  {
    name: 'free tools with an optional credential',
    files: tree({ rules: { 'GET /v1/words': oldRule({ guard: 'PublicToolCaller' }) }, paths: words({ ...same, credential: 'optional' }) }),
  },
  {
    name: 'a handler that checked the caller itself',
    files: tree({ rules: { 'GET /v1/words': oldRule({ guard: null, integration_access: null }) }, paths: words({ credential: 'none' }) }),
  },
  { name: 'a scope that went away', files: tree({ paths: words({ ...same, integration_access: undefined }) }), expect: /GET \/v1\/words: scope is null, the old guard read "read"/ },
  { name: 'a credential that is optional now', files: tree({ paths: words({ ...same, credential: 'optional' }) }), expect: /credential is "optional", the old guard read "required"/ },
  { name: 'viewers that may change it', files: tree({ paths: words({ ...same, open_to_viewers: true }) }), expect: /viewers is true, the old guard read false/ },
  { name: 'owners only', files: tree({ paths: words({ ...same, audience: 'owners' }) }), expect: /owners is true, the old guard read false/ },
  {
    name: 'another account',
    files: tree({ rules: { 'GET /v1/words': oldRule({ account_required: { value: 'keep words', on: 'route' } }) }, paths: words({ ...same, account_required: 'keep letters' }) }),
    expect: /account is "keep letters", the old guard read "keep words"/,
  },
  { name: 'the demo refuses it', files: tree({ paths: words({ ...same, demo_unavailable: 'Not in the demo.' }) }), expect: /demo is true, the old guard read false/ },
  { name: 'no rule', files: tree({ paths: { '/v1/words': { get: {} } } }), expect: /GET \/v1\/words has no access rule/ },
];

await runGuard({ name: 'route rules', check, planted });
