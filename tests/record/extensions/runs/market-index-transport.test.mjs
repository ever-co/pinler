// SPDX-License-Identifier: Apache-2.0
// Drives the old providers through the supplier fixture of the old browser test of the market index
// (`apps/web/tests/fixtures/market-index-transport.mjs`), with the project and inputs of
// `apps/web/tests/integrated/market-source-mentions.spec.ts`. Run under `record-hooks.mjs`.
import test from 'node:test';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';

const old = (path) => import(pathToFileURL(join(process.env.G22_OLD_CODE, path)).href);
await old('apps/web/tests/fixtures/market-index-transport.mjs');
const { runProvider } = await old('packages/providers/dist/index.js');

const context = {
  domain: 'library.example.test', market: 'US', language: 'en',
  credentials: { login: 'market-test', password: 'market-test-fixture' },
};

test('market source domains for a buyer topic', async () => {
  await runProvider('dataforseo', 'market-sources', { keyword: 'inventory forecasting' }, context);
});

test('monthly source mentions on the chat platform', async () => {
  const input = { target: 'library.example.test', platform: 'chat_gpt', dateFrom: '2025-09-01', dateTo: '2025-11-30' };
  await runProvider('dataforseo', 'market-history', input, context);
});
