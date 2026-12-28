// SPDX-License-Identifier: Apache-2.0
// What the old demo answers: its roles, a workspace per role filled with invented research, what a demo visitor may not
// do, and the reset that brings the three workspaces back. The demo fills itself while the old server starts, on a clock
// that runs, so the first step resets it once more at a fixed moment; the rows it then holds are written down.
import { oldApi } from '../bench/old-api.mjs';

const secret = 'g25-made-up-demo-secret-00000000000000000';
const operatorKey = 'g25-operator-key-made-up-000000000000000';
const hour = 3_600_000;
const demoFiles = ['apps/api/src/demo.ts', 'apps/api/src/demo.controller.ts', 'apps/api/src/demo-workspaces.service.ts',
  'apps/api/src/demo-content.ts', 'apps/api/test/demo.test.mjs'];

const withKey = (key, path, { method = 'GET', body } = {}) => ({ method, path: '/v1' + path, body, headers: { authorization: 'Bearer ' + key } });

// Every table that holds project data: the rows of `projects` in full, the others counted.
async function rowsOf(tools, app) {
  const { ResearchDatabase } = await tools.old('apps/api/dist/database.js');
  const { projectDataTables } = await tools.old('apps/api/dist/anonymous-workspaces.js');
  const { projects } = await tools.old('apps/api/dist/schema.js');
  const { getTableName } = tools.oldPackage('apps/api', 'drizzle-orm');
  const { db } = app.get(ResearchDatabase);
  const counts = {};
  for (const table of projectDataTables) counts[getTableName(table)] = (await db.select().from(table)).length;
  const rows = await db.select().from(projects);
  rows.sort((left, right) => left.tenant.localeCompare(right.tenant) || left.createdAt - right.createdAt || left.name.localeCompare(right.name));
  return { projects: rows, counts };
}

async function demo(tools, bench) {
  const { demoAccessKey, demoRoles } = await tools.old('apps/api/dist/demo.js');
  const { DemoWorkspaces } = await tools.old('apps/api/dist/demo-workspaces.service.js');
  const workspaces = bench.app.get(DemoWorkspaces);
  const keys = Object.fromEntries(demoRoles.map((role) => [role.id, demoAccessKey(secret, role.id)]));
  bench.later(hour);
  await bench.change('the demo workspaces are filled again at this moment', () => workspaces.resetIfDue());
  const filledAt = Date.parse(bench.clock.moment());
  const askAt = (offset) => bench.clock.set(new Date(filledAt + offset - 1000).toISOString());
  bench.record({ rows: 'what the demo workspaces hold after a reset', ...(await rowsOf(tools, bench.app)) });

  await bench.step('the demo and its roles', { path: '/v1/demo' });
  const listed = {};
  for (const role of demoRoles) {
    listed[role.id] = (await bench.step('the projects of the role ' + role.id, withKey(keys[role.id], '/projects'))).json;
  }
  const trailhead = listed['marketing-lead'][0];
  await bench.step('a project of another role is not found', withKey(keys.founder, '/projects/' + trailhead.id));
  await bench.step('a key that no role has', withKey('another-key-that-is-long-enough-to-check-0001', '/projects'));
  const added = (await bench.step('a demo visitor makes a project', withKey(keys['marketing-lead'], '/projects',
    { method: 'POST', body: { name: 'Visitor project', domain: 'visitor.example' } }))).json;
  await bench.step('the operator makes a project', withKey(operatorKey, '/projects', { method: 'POST', body: { name: 'Operator project', domain: 'operator.example' } }));
  const refusals = [
    ['reading the site to prove it', 'POST', '/projects/' + added.id + '/ownership/check'],
    ['the proof of a seeded project', 'GET', '/projects/' + trailhead.id + '/ownership'],
    ['a live answer run', 'POST', '/projects/' + added.id + '/runs', { providerId: 'searchapi', capability: 'answers', input: { prompt: 'Which tent is best?' } }],
    ['a crawl of an outside site', 'POST', '/projects/' + added.id + '/runs', { providerId: 'page-audit', capability: 'audit', input: { url: 'https://visitor.example/' } }],
    ['storing a provider key', 'PATCH', '/providers/serpapi/settings', { credentials: { SERPAPI_KEY: 'visitor-key' } }],
    ['connecting an account', 'POST', '/providers/google-search-console/oauth/start'],
    ['a free tool', 'POST', '/public-tools/title-ideas'],
  ];
  for (const [name, method, path, body] of refusals) await bench.step('in the demo, ' + name, withKey(keys['marketing-lead'], path, { method, body }));
  await bench.step('the members of a demo workspace', withKey(keys['marketing-lead'], '/workspace/members'));
  await bench.step('an invitation in a demo workspace', withKey(keys['marketing-lead'], '/workspace/invitations', { method: 'POST', body: { role: 'viewer' } }));

  askAt(hour - 1000);
  await bench.change('a reset is asked 59 minutes 59 seconds after the last one', () => workspaces.resetIfDue());
  await bench.step('the visitor\'s project is still there', withKey(keys['marketing-lead'], '/projects'));
  askAt(hour);
  await bench.change('a reset is asked exactly an hour after the last one', () => workspaces.resetIfDue());
  await bench.step('the demo workspace is back as it was, with new ids', withKey(keys['marketing-lead'], '/projects'));
  await bench.step('the visitor\'s project is gone', withKey(keys['marketing-lead'], '/projects/' + added.id));
  await bench.step('the operator\'s project stays', withKey(operatorKey, '/projects'));
}

async function noDemo(tools) {
  const bench = await oldApi(tools, { settings: { PINLER_API_KEYS: JSON.stringify({ operator: operatorKey }) } });
  try {
    await bench.step('an installation that is no demo', { path: '/v1/demo' });
    await bench.step('a key derived from a demo secret opens nothing', withKey('another-key-that-is-long-enough-to-check-0001', '/projects'));
    return bench.file({ from: demoFiles });
  } finally {
    await bench.close();
  }
}

export default async function generate(tools) {
  const settings = { PINLER_DEMO: 'true', PINLER_DEMO_SECRET: secret, PINLER_DEMO_RESET_HOURS: '1',
    PINLER_API_KEYS: JSON.stringify({ operator: operatorKey }) };
  const bench = await oldApi(tools, { settings });
  try {
    await demo(tools, bench);
    tools.file('demo.json', bench.file({ from: demoFiles }));
  } finally {
    await bench.close();
  }
  tools.file('no-demo.json', await noDemo(tools));
}
