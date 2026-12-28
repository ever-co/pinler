// SPDX-License-Identifier: Apache-2.0
// Drives the old providers through the supplier fixture of the old tool-server test (`commercial-fetch.mjs`), with the
// project and the inputs that test sends (`apps/mcp/test/transport.test.mjs`, `fixtures/commercial-checks.mjs`).
// Run under `record-hooks.mjs`, which writes down each request, the fixture's answer and the old result.
import test from 'node:test';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const old = (path) => import(pathToFileURL(join(process.env.G22_OLD_CODE, path)).href);
await old('apps/mcp/test/fixtures/commercial-fetch.mjs');
const { runProvider } = await old('packages/providers/dist/index.js');

const project = { domain: 'example.org', market: 'US', language: 'en' };
const supplier = { ...project, credentials: { login: 'fixture', password: 'local-only' } };
const answers = { ...project, credentials: { apiKey: 'answer-fixture' } };
const geo = { locationCode: 2724 };
const competitor = 'WWW.OTHER.EXAMPLE';

const cases = [
  ['keywords', { ...geo, keyword: 'packing cases' }],
  ['competitors', geo],
  ['domain', geo],
  ['keyword-gap', { ...geo, competitor }],
  ['backlinks', {}],
  ['links', {}],
  ['link-gap', { competitor }],
  ['keywords', { ...geo, keyword: 'no matching row' }],
  ['keywords', { ...geo, keyword: 'invalid supplier task' }],
];

for (const [operation, input] of cases) {
  test('dataforseo ' + operation + ' ' + JSON.stringify(input), async () => {
    await runProvider('dataforseo', operation, input, supplier).catch(() => undefined);
  });
}

test('serpapi answers through the two-step overview', async () => {
  await runProvider('serpapi', 'answers', { engine: 'google_ai_overview', prompt: 'Transport overview?' }, answers);
});
