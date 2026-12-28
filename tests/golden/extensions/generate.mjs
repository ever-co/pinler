// SPDX-License-Identifier: Apache-2.0
// What the old extension points answer, written by the old code (spec 022, lane F). The parts live in
// tests/record/extensions; each runs in a process of its own, so one part's registrations never reach another.
import { readdir } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { recordOldTest } from '../../record/extensions/old-tests.mjs';
import { inChild } from '../../record/extensions/separate.mjs';

// The clock of the generator: dates "until today" are judged against this moment.
export const moment = '2026-12-10T09:00:00.000Z';
// Loading the old providers takes seconds, so a few parts run at once.
const atOnce = 3;

const pretty = (value) => JSON.stringify(value, null, 2) + '\n';

// One case per line, as the frame writes them, so a change shows as the line of its case.
function casesFile(from, cases) {
  return '{\n"from": ' + JSON.stringify(from) + ',\n"cases": [\n' + cases.map((one) => JSON.stringify(one)).join(',\n') + '\n]\n}\n';
}

// Each list one item per line, so a change shows as the line of its case.
function linesFile(sections) {
  const member = ([name, value]) => {
    const isList = Array.isArray(value);
    if (!isList) return JSON.stringify(name) + ': ' + JSON.stringify(value);
    return JSON.stringify(name) + ': [\n' + value.map((item) => JSON.stringify(item)).join(',\n') + '\n]';
  };
  return '{\n' + Object.entries(sections).map(member).join(',\n') + '\n}\n';
}

// One call per line: the recorded answers of a few calls are megabytes long.
function recordedFile(from, tests) {
  const testLines = tests.map(({ name, line, passed, calls }) => '{"name": ' + JSON.stringify(name) + ', "line": ' + line
    + ', "passed": ' + passed + ', "calls": [\n' + calls.map((call) => JSON.stringify(call)).join(',\n') + '\n]}');
  return '{\n"from": ' + JSON.stringify(from) + ',\n"tests": [\n' + testLines.join(',\n') + '\n]\n}\n';
}

const index = 'packages/providers/src/index.ts';
const registries = [index, 'packages/providers/src/writers.ts', 'packages/providers/src/rules.ts'];

const inPart = (part, name, options = {}) => (oldCode) => inChild(oldCode, part, name, options);

const parts = [
  [inPart('lists.mjs', 'all'), (found, file) => {
    file('registries.json', pretty(found.registries));
    file('limits.json', pretty(found.limits));
    file('configured.json', pretty(found.configured));
  }],
  [inPart('plans.mjs', 'plans', { moment }), (found, file) => {
    file('plan.json', casesFile([index, 'apps/api/src/provider-gateway.ts'], found.cases));
    file('plan-counts.json', casesFile([index], found.counts));
  }],
  [inPart('registration.mjs', 'registration'), (found, file) => file('registration.json', pretty({ from: registries, ...found }))],
  [inPart('documents.mjs', 'documents'), (found, file) => {
    const from = ['packages/providers/src/packs.ts', 'apps/api/src/report-definitions.ts'];
    file('documents.json', linesFile({ from, ...found }));
  }],
];

// The old test files whose calls are recorded: every supplier answer they hold, and what the old code made of it.
const oldTests = ['providers', 'sitemaps', 'audit-bounds', 'structured-page', 'served-pages', 'suppliers', 'citation-evidence',
  'numbered-citations', 'observed-model', 'search-surface-evidence', 'rank-coverage', 'autocomplete', 'keyword-overview',
  'commercial-research', 'market-mentions', 'serpapi-receipts', 'searchapi', 'searchapi-consumers', 'searchapi-resolve',
  'local-grid', 'prism', 'google-properties', 'writers', 'video-search', 'news-search', 'video-transcript'];
// Old tests that hold the audit to a duration of under a second: they pass only on an idle machine, so they run last,
// alone, and their two recordings one after the other.
const timedTests = new Set(['audit-bounds']);

// The model client sends its version date as a header; the date is written in the library, not in the old code.
const libraryConstants = ['packages/providers/node_modules/@anthropic-ai/sdk/client.mjs'];

async function providerSources(oldCode) {
  const folder = 'packages/providers/src';
  const names = (await readdir(join(oldCode, folder))).filter((name) => name.endsWith('.ts')).sort();
  return [...names.map((name) => folder + '/' + name), ...libraryConstants];
}

for (const name of oldTests) {
  const testFile = 'packages/providers/test/' + name + '.test.mjs';
  const alone = timedTests.has(name);
  const run = async (oldCode) => recordOldTest(oldCode, testFile, await providerSources(oldCode), { inTurn: alone });
  parts.push([run, (tests, file) => file('old-' + name + '.json', recordedFile(testFile, tests)), { alone }]);
}

// The old API tests that hold supplier answers (the "a" cells of the files.md table) and the two readers ported here.
// Their golden file is `old-api-<test>.json`, except the two readers, which the ledger names `old-<test>.json`.
const apiTests = ['market-index', 'public-tools', 'alerts', 'serpapi-answer-metering', 'connections', 'local-grid',
  'github-reader', 'listing-reader'];
const portedReaders = new Set(['github-reader', 'listing-reader']);
// Dates the old alerts test builds as '2026-08-0' + t (alerts.test.mjs:50).
const builtValues = { alerts: Array.from({ length: 9 }, (_, at) => '2026-08-0' + (at + 1)) };

async function apiSources(oldCode) {
  const folder = 'apps/api/src';
  const names = (await readdir(join(oldCode, folder))).filter((name) => name.endsWith('.ts')).sort();
  return [...names.map((name) => folder + '/' + name), ...(await providerSources(oldCode))];
}

for (const name of apiTests) {
  const testFile = 'apps/api/test/' + name + '.test.mjs';
  const golden = portedReaders.has(name) ? 'old-' + name : 'old-api-' + name;
  const written = builtValues[name] ?? [];
  const run = async (oldCode) => recordOldTest(oldCode, testFile, await apiSources(oldCode), { written });
  parts.push([run, (tests, file) => file(golden + '.json', recordedFile(testFile, tests))]);
}

// The supplier fixtures of the old tool-server and browser tests, driven with the inputs those tests send
// (tests/record/extensions/runs). The file a fixture is recorded in names the fixture.
const fixtures = [
  ['commercial-fetch', 'apps/mcp/test/fixtures/commercial-fetch.mjs', []],
  ['market-index-transport', 'apps/web/tests/fixtures/market-index-transport.mjs', []],
  ['google-transport', 'apps/api/test/fixtures/google-transport.mjs', ['apps/api/src/google-oauth.service.ts']],
];
const runsFolder = resolve(dirname(fileURLToPath(import.meta.url)), '../../record/extensions/runs');

for (const [name, fixture, otherSources] of fixtures) {
  const runFile = join(runsFolder, name + '.test.mjs');
  const run = async (oldCode) => recordOldTest(oldCode, runFile, [fixture, ...otherSources, ...(await providerSources(oldCode))]);
  parts.push([run, (tests, file) => file('fixture-' + name + '.json', recordedFile(fixture, tests))]);
}

// Made-up corpora read by the old readers (T504), one case per line in a file per corpus.
parts.push([inPart('corpora.mjs', 'all'), (found, file) => {
  const from = {
    robots: ['packages/providers/src/crawler.ts'],
    sitemaps: ['packages/providers/src/sitemaps.ts'],
    pages: ['packages/providers/src/audit.ts'],
    answers: ['packages/providers/src/citations.ts', 'packages/providers/src/answers.ts'],
  };
  for (const [corpus, cases] of Object.entries(found)) file('corpus-' + corpus + '.json', casesFile(from[corpus], cases));
}]);

// Answers no old test holds (T518), and every refusal of the old source-control clients (T503), written by hand in
// tests/record/extensions/runs and read by the old code.
const missing = [['missing-answers', 'missing-answers'], ['missing-model-errors', 'model-errors'], ['missing-audit-limits', 'audit-limits'],
  ['missing-source-control', 'source-control']];
for (const [golden, runName] of missing) {
  const runFile = join(runsFolder, runName + '.test.mjs');
  const from = 'tests/record/extensions/runs/' + runName + '.test.mjs';
  const run = async (oldCode) => recordOldTest(oldCode, runFile, await providerSources(oldCode));
  parts.push([run, (tests, file) => file(golden + '.json', recordedFile(from, tests))]);
}

// The frame hands out `oldPath` once pull request 238 is merged; before that the default place of the old checkout.
function oldCheckout(tools) {
  if (tools.oldPath) return tools.oldPath('.');
  return resolve(dirname(fileURLToPath(import.meta.url)), '../../../../pinler-old');
}

async function allParts(oldCode) {
  const found = new Array(parts.length);
  const shared = parts.map((part, at) => at).filter((at) => !parts[at][2]?.alone);
  const alone = parts.map((part, at) => at).filter((at) => parts[at][2]?.alone);
  let next = 0;
  async function worker() {
    while (next < shared.length) {
      const at = shared[next];
      next += 1;
      found[at] = await parts[at][0](oldCode);
    }
  }
  await Promise.all(Array.from({ length: atOnce }, worker));
  for (const at of alone) found[at] = await parts[at][0](oldCode);
  return found;
}

export default async function generate(tools) {
  const found = await allParts(oldCheckout(tools));
  parts.forEach(([, write], at) => write(found[at], tools.file));
}
