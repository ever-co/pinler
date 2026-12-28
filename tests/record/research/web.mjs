// SPDX-License-Identifier: Apache-2.0
// Loads files of the old web app for the research generator, and writes what its small research helpers answer: the
// labels of a rank, the sentences of authority and cost, the CSV of a run's findings and the profile of a chat model.
import { createHash } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { createRequire, registerHooks } from 'node:module';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { namedCases } from './cases.mjs';

const marker = 'g24-web';
const scriptName = /\.[cm]?[jt]sx?$/;
let loader;

function isMarked(url) {
  return url.startsWith('file:') && new URL(url).searchParams.has(marker);
}

// `names` are functions a file keeps to itself that a generator renders all the same; the file on disk stays as it is.
function markedFile(url, names = '') {
  const found = new URL(url);
  found.search = '?' + marker + (names ? '=' + names : '');
  return found.href;
}

// A style module gives each class its own name, which is all a rendered sentence needs of it.
const styleModule = 'export default new Proxy({}, { get: (_, name) => String(name) });';

function localFile(specifier, parent) {
  const plain = new URL(specifier, parent);
  const candidates = scriptName.test(plain.pathname) ? [plain] : [new URL(specifier + '.ts', parent), new URL(specifier + '.tsx', parent)];
  return candidates.find((url) => existsSync(fileURLToPath(url)));
}

// The old web files are TypeScript with parameter properties and JSX, which plain type stripping refuses, and they import
// without extensions. The SWC of the old Next turns them into JavaScript. Only files reached through the loader go this
// way, marked in their address, so the other generators keep their own copies.
export async function webLoader(oldCode) {
  if (loader) return loader;
  const web = join(oldCode, 'apps/web');
  const require = createRequire(join(web, 'package.json'));
  const swc = require('next/dist/build/swc/index.js');
  await swc.loadBindings();
  registerHooks({
    resolve(specifier, context, next) {
      const parent = context.parentURL;
      if (!parent || !isMarked(parent)) return next(specifier, context);
      if (specifier.startsWith('.') && specifier.endsWith('.css')) return { url: markedFile(new URL(specifier, parent)), shortCircuit: true };
      if (specifier.startsWith('.')) {
        const found = localFile(specifier, parent);
        if (found) return { url: markedFile(found), shortCircuit: true };
      }
      if (specifier.startsWith('node:')) return next(specifier, context);
      return { url: pathToFileURL(require.resolve(specifier)).href, shortCircuit: true };
    },
    load(url, context, next) {
      const isStyle = isMarked(url) && new URL(url).pathname.endsWith('.css');
      if (isStyle) return { format: 'module', source: styleModule, shortCircuit: true };
      const isTypeScript = isMarked(url) && /\.tsx?$/.test(new URL(url).pathname);
      if (!isTypeScript) return next(url, context);
      const filename = fileURLToPath(url);
      const options = { filename, module: { type: 'es6' }, jsc: { target: 'es2022',
        parser: { syntax: 'typescript', tsx: filename.endsWith('.tsx') }, transform: { react: { runtime: 'automatic' } } } };
      const names = new URL(url).searchParams.get(marker);
      const code = swc.transformSync(readFileSync(filename, 'utf8'), options).code;
      const source = names ? code + '\nexport { ' + names + ' };\n' : code;
      return { format: 'module', source, shortCircuit: true };
    },
  });
  const load = (path, names = []) => import(markedFile(pathToFileURL(join(oldCode, path)).href, names.join(',')));
  loader = { load, require };
  return loader;
}

const evidence = (status, returned, extra = {}) => ({ runId: 'run-1', index: 3, returned, status, observedAt: '2026-06-10T08:00:00.000Z',
  dateSource: 'supplier', ...extra });
const rank = (latestPosition, latestEvidence) => ({ providerId: 'serpapi', series: 'a'.repeat(64), keyword: 'tea shop', samples: 3,
  rankedSamples: latestPosition === null ? 0 : 1, bestPosition: latestPosition, latestPosition, ...(latestEvidence ? { latestEvidence } : {}) });
const reading = (rank, rankScale, referringDomains) => ({ runId: 'run-1', providerId: 'dataforseo', measuredAt: '2026-06-10T08:00:00.000Z',
  rank, rankScale, referringDomains });

function sentenceInputs() {
  return [
    ['rank at position 4', 'rankLabel', rank(4, evidence('ranked', null))],
    ['rank at position 1 without evidence', 'rankLabel', rank(1)],
    ['a position wins over the state', 'rankLabel', rank(2, evidence('empty-results', 0))],
    ['found without a position', 'rankLabel', rank(null, evidence('found-without-position', null))],
    ['absent from 1 result', 'rankLabel', rank(null, evidence('outside-observed', 1))],
    ['absent from 8 results', 'rankLabel', rank(null, evidence('outside-observed', 8))],
    ['absent from 0 results', 'rankLabel', rank(null, evidence('outside-observed', 0))],
    ['absent, count unknown', 'rankLabel', rank(null, evidence('outside-observed', null))],
    ['empty results', 'rankLabel', rank(null, evidence('empty-results', 0))],
    ['partial results', 'rankLabel', rank(null, evidence('partial-results', 4))],
    ['unknown state', 'rankLabel', rank(null, evidence('unknown', null))],
    ['no evidence', 'rankLabel', rank(null)],
    ['path of the evidence', 'rankEvidencePath', evidence('ranked', null)],
    ['path of evidence at index 0 with an odd run id', 'rankEvidencePath', evidence('ranked', null, { runId: 'run 1/é', index: 0 })],
    ['rank on its scale', 'rankText', reading(42, [0, 100], 9)],
    ['rank 0 on its scale', 'rankText', reading(0, [0, 1000], 9)],
    ['rank without a scale', 'rankText', reading(42, null, 9)],
    ['no rank', 'rankText', reading(null, [0, 100], 9)],
    ['a fraction of a rank', 'rankText', reading(41.5, [1, 10], 9)],
    ['count 0', 'countText', 0],
    ['count 1250', 'countText', 1250],
    ['count missing', 'countText', null],
    ['change up', 'changeText', 15],
    ['change down', 'changeText', -3],
    ['no change', 'changeText', 0],
    ['change missing', 'changeText', null],
    ['change of a fraction', 'changeText', 0.5],
    ['measured line with the supplier id', 'measuredLine', { site: 'example.com', latest: reading(42, [0, 100], 9), previous: null, change: null }],
    ['measured line with a supplier name', 'measuredLine', { site: 'shop.example.org', latest: reading(42, [0, 100], 9), previous: null, change: null },
      'Example Links'],
    ['label of each bucket', 'citationLabels'],
    ['name of a known operation', 'operationName', 'local-grid'],
    ['name of an unknown operation', 'operationName', 'brand-new-thing'],
    ['name of an empty operation', 'operationName', ''],
    ['label of each audit coverage', 'coverageLabel'],
    ['date of an audit', 'auditDate', '2026-06-10T08:30:00.000Z'],
    ['date of an audit at the end of a day', 'auditDate', '2026-06-01T23:59:59.999Z'],
    ['one planned call and a cost range', 'EstimateNotice', { meteredRuns: 1, plannedCalls: 1, cost: { currency: 'USD', minimum: 0.02, maximum: 0.05, samples: 20 } }],
    ['ten planned calls, no cost data', 'EstimateNotice', { meteredRuns: 1, plannedCalls: 10, cost: null }],
    ['no planned calls, one metered run', 'EstimateNotice', { meteredRuns: 1, plannedCalls: null, cost: null }],
    ['no planned calls, three metered runs, a cost in euros', 'EstimateNotice',
      { meteredRuns: 3, plannedCalls: null, cost: { currency: 'EUR', minimum: 1, maximum: 1, samples: 1 } }],
    ['zero planned calls', 'EstimateNotice', { meteredRuns: 0, plannedCalls: 0, cost: null }],
  ];
}

const cited = (details, extra = {}) => ({ kind: 'citation', label: 'Page', value: 'https://a.example/p', url: 'https://a.example/p',
  ...(details === undefined ? {} : { details }), ...extra });
const marked = (attachment, passages, extra = {}) => cited({ attachment, ...(passages === undefined ? {} : { passages }), ...extra });

// The explanation of a saved citation (evidence.tsx:12-59): whose source it is, how the answer attached it, its passages.
function citationInputs() {
  const explain = (name, observation) => [name, 'CitationExplanation', observation];
  return [
    explain('a project source by its mark', cited({ relationship: 'project' })),
    explain('a project source by owned true', cited({ owned: true, relationship: 'competing', matchedDomain: 'rival.example' })),
    explain('owned as text is no project source', cited({ owned: 'true' })),
    explain('a competing source with its domain', cited({ relationship: 'competing', matchedDomain: 'rival.example' })),
    explain('a competing source with a domain that is no text', cited({ relationship: 'competing', matchedDomain: 7 })),
    explain('an unclassified source with a domain', cited({ matchedDomain: 'other.example' })),
    explain('a citation without details', cited(undefined)),
    explain('a marked span', marked('provider-span')),
    explain('a block of the supplier', marked('provider-block')),
    explain('a numbered marker without a number', marked('provider-marker')),
    explain('a markdown link', marked('markdown-link')),
    explain('a source list', marked('source-list')),
    explain('an unknown attachment', marked('footnote')),
    explain('an attachment that is no text', marked(7)),
    ...[0, 1, 1.5, '2', -1, 2 ** 53, 9007199254740991, null].map((referenceNumber) => explain('marker number ' + JSON.stringify(referenceNumber),
      marked('provider-marker', [{ referenceNumber, quote: 'Tea is sold here.' }]))),
    explain('marker number only in the second passage', marked('provider-marker', [{ quote: 'First.' }, { referenceNumber: 2, quote: 'Second.' }])),
    explain('a span number is no source number', marked('provider-span', [{ referenceNumber: 2, quote: 'Tea.' }])),
    explain('passages that are empty, no text or no object are left out', marked('markdown-link', [{ quote: '' }, { quote: 7 }, null, 'text', { quote: 'Kept.' }])),
    explain('passages outside Latin', marked('markdown-link', [{ quote: '東京でお茶 🍵' }, { quote: 'Чай' }])),
    explain('more matching passages than quotes', marked('markdown-link', [{ quote: 'One.' }], { passageCount: 3 })),
    explain('as many matching passages as quotes', marked('markdown-link', [{ quote: 'One.' }], { passageCount: 1 })),
    explain('a passage count as text', marked('markdown-link', [{ quote: 'One.' }], { passageCount: '3' })),
    explain('a passage count without passages', marked('source-list', undefined, { passageCount: 2 })),
    explain('passages that are no list', marked('markdown-link', { quote: 'One.' }, { passageCount: 2 })),
    explain('an excerpt other than the address', cited({}, { value: 'Green tea, fresh.' })),
    explain('an empty excerpt', cited({}, { value: '' })),
    explain('no excerpt', cited({}, { value: null })),
  ];
}

const indexed = (kind, value, details) => ({ kind, label: 'Index', value, ...(details === undefined ? {} : { details }) });

// The reading of the supplier's answer index (indexed-market-reading.tsx:4-71): its counts, its receipt and its platform.
function marketInputs() {
  const reading = (name, observation) => [name, 'IndexedMarketReading', observation];
  const label = (name, observation) => [name, 'marketObservationLabel', observation];
  return [
    reading('a source domain with its counts', indexed('market-source-domain', 1234, { aiSearchVolume: 5600 })),
    reading('a month of mentions', indexed('market-mention-month', 0, { aiSearchVolume: 0 })),
    ...[-1, 2.5, '12', null, 2 ** 53, 9007199254740991].map((value) => reading('mentions ' + JSON.stringify(value), indexed('market-source-domain', value, {}))),
    reading('no details', indexed('market-source-domain', 3)),
    reading('platform google', indexed('market-source-domain', 3, { platform: 'google' })),
    reading('platform chat_gpt', indexed('market-source-domain', 3, { platform: 'chat_gpt' })),
    reading('an unknown platform', indexed('market-source-domain', 3, { platform: 'other' })),
    reading('a platform that is no text', indexed('market-source-domain', 3, { platform: 7 })),
    reading('a receipt with every field', indexed('collection-receipt', 2, { returnedRows: 150, keyword: 'green tea', target: 'example.com',
      dateFrom: '2026-01-01', dateTo: '2026-06-01', location: 2840, language: 'en', platform: 'google' })),
    reading('a receipt with fields that are empty or no text', indexed('collection-receipt', 1, { returnedRows: -1, keyword: '', target: null,
      dateFrom: { at: 'x' }, dateTo: ['x'], location: true })),
    reading('a receipt without details', indexed('collection-receipt', 'many')),
    label('label of a source domain', indexed('market-source-domain', 1)),
    label('label of a month', indexed('market-mention-month', 1)),
    label('label of a receipt of the answer index', indexed('collection-receipt', 1, { scope: 'supplier-answer-index' })),
    label('a receipt of another scope has no label', indexed('collection-receipt', 1, { scope: 'page' })),
    label('another kind has no label', indexed('citation', 1)),
  ];
}

// Components are rendered to markup; their props are what the case gives.
const componentProps = { EstimateNotice: 'estimate', CitationExplanation: 'observation', IndexedMarketReading: 'observation' };

async function sentenceFile(tools, loader) {
  const { renderToStaticMarkup } = loader.require('react-dom/server');
  const helpers = {
    ...(await loader.load('apps/web/src/lib/rank-evidence.ts')),
    ...(await loader.load('apps/web/src/lib/authority.ts')),
    ...(await loader.load('apps/web/src/lib/citation-labels.ts')),
    ...(await loader.load('apps/web/src/lib/models.ts')),
    ...(await loader.load('apps/web/src/lib/audit-history.ts')),
    ...(await loader.load('apps/web/src/components/research.tsx')),
    ...(await loader.load('apps/web/src/components/evidence.tsx', ['CitationExplanation'])),
    ...(await loader.load('apps/web/src/components/indexed-market-reading.tsx')),
  };
  const { createElement } = loader.require('react');
  const run = (name, ...values) => {
    const helper = helpers[name];
    const prop = componentProps[name];
    if (prop) return renderToStaticMarkup(createElement(helper, { [prop]: values[0] }));
    if (typeof helper !== 'function') return helper;
    return helper(...values);
  };
  return namedCases(tools.file, 'web-sentences', ['apps/web/src/lib/rank-evidence.ts', 'apps/web/src/lib/authority.ts',
    'apps/web/src/lib/citation-labels.ts', 'apps/web/src/lib/models.ts', 'apps/web/src/lib/audit-history.ts',
    'apps/web/src/components/research.tsx', 'apps/web/src/components/evidence.tsx', 'apps/web/src/components/indexed-market-reading.tsx'],
  run, [...sentenceInputs(), ...citationInputs(), ...marketInputs()]);
}

const finding = (kind, label, value, url, details) => ({ kind, label, value, ...(url === undefined ? {} : { url }), ...(details === undefined ? {} : { details }) });

function csvInputs() {
  const run = (observations) => ({ id: 'run-1', providerId: 'serpapi', capability: 'answers', createdAt: '2026-06-10T08:00:00.000Z', observations });
  return [
    ['a run without findings', run([])],
    ['an answer, a citation and a count', run([finding('answer', 'Who sells tea?', 'Green tea from Example.', undefined, { engine: 'Engine A' }),
      finding('citation', 'Page', 'Reference', 'https://rival.example/tea', { relationship: 'competing' }), finding('cited-pages', 'Owned pages', 0)])],
    ['values that a spreadsheet would run', run([finding('answer', '=1+1', '+49 30 000000', 'https://example.com/?a=1,2'),
      finding('answer', '@example', '-3', undefined, {}), finding('mention', 'Project', -3)])],
    ['quotes, commas and line ends', run([finding('answer', 'line, "one"\nwith éclair', 'first\r\nsecond', undefined, { note: 'a "b"' })])],
    ['empty and missing values', run([finding('answer', '', null), finding('answer', ' ', undefined)])],
    ['numbers', run([finding('rank', 'tea', 3), finding('rank', 'tea', 2.5), finding('rank', 'tea', 1e21), finding('rank', 'tea', -0)])],
    ['text outside the basic plane', run([finding('answer', '東京でお茶 🍵', 'Wer verkauft Tee?', 'https://例え.example/茶')])],
  ];
}

const profileKey = 'g24-key';
const hashedKey = createHash('sha256').update(profileKey).digest('hex');
const workspaceRef = 'b'.repeat(64);

function profileInputs() {
  const named = (model, origin) => JSON.stringify({ [workspaceRef]: { model, origin } });
  return [
    ['not set', 'key', undefined, profileKey],
    ['empty', 'key', '', profileKey],
    ['not JSON', 'key', 'not json', profileKey],
    ['a list', 'key', '[]', profileKey],
    ['null', 'key', 'null', profileKey],
    ['no entry for the key', 'key', '{}', profileKey],
    ['an entry for another key', 'key', JSON.stringify({ ['c'.repeat(64)]: { model: 'model-a', origin: 'https://model.test' } }), profileKey],
    ['the entry under the SHA-256 of the key', 'key', JSON.stringify({ [hashedKey]: { model: 'model-a', origin: 'https://model.test' } }), profileKey],
    ['an entry under the key itself', 'key', JSON.stringify({ [profileKey]: { model: 'model-a', origin: 'https://model.test' } }), profileKey],
    ['the workspace entry', 'workspace', named('model-a', 'https://model.test'), workspaceRef],
    ['origin with a slash', 'workspace', named('model-a', 'https://model.test/'), workspaceRef],
    ['origin with a port', 'workspace', named('model-a', 'https://model.test:8443'), workspaceRef],
    ['origin with a path', 'workspace', named('model-a', 'https://model.test/v1'), workspaceRef],
    ['origin with a query', 'workspace', named('model-a', 'https://model.test/?a=1'), workspaceRef],
    ['origin with a fragment', 'workspace', named('model-a', 'https://model.test/#a'), workspaceRef],
    ['origin with a user', 'workspace', named('model-a', 'https://user@model.test'), workspaceRef],
    ['origin with a password', 'workspace', named('model-a', 'https://user:secret@model.test'), workspaceRef],
    ['plain http elsewhere', 'workspace', named('model-a', 'http://model.test'), workspaceRef],
    ['plain http on localhost', 'workspace', named('model-a', 'http://localhost:11434'), workspaceRef],
    ['plain http on LOCALHOST', 'workspace', named('model-a', 'http://LOCALHOST:11434'), workspaceRef],
    ['plain http on 127.0.0.1', 'workspace', named('model-a', 'http://127.0.0.1:11434'), workspaceRef],
    ['plain http on [::1]', 'workspace', named('model-a', 'http://[::1]:11434'), workspaceRef],
    ['plain http on 127.0.0.2', 'workspace', named('model-a', 'http://127.0.0.2:11434'), workspaceRef],
    ['another scheme', 'workspace', named('model-a', 'ftp://model.test'), workspaceRef],
    ['origin that is no address', 'workspace', named('model-a', 'not an address'), workspaceRef],
    ['origin not text', 'workspace', named('model-a', 7), workspaceRef],
    ['model empty', 'workspace', named('', 'https://model.test'), workspaceRef],
    ['model blank', 'workspace', named('   ', 'https://model.test'), workspaceRef],
    ['model of 200 characters', 'workspace', named('m'.repeat(200), 'https://model.test'), workspaceRef],
    ['model of 201 characters', 'workspace', named('m'.repeat(201), 'https://model.test'), workspaceRef],
    ['model not text', 'workspace', named(7, 'https://model.test'), workspaceRef],
    ['model with spaces around', 'workspace', named(' model-a ', 'https://model.test'), workspaceRef],
    ['entry null', 'workspace', JSON.stringify({ [workspaceRef]: null }), workspaceRef],
    ['no workspace', 'workspace', named('model-a', 'https://model.test'), null],
    ['workspace in capitals', 'workspace', JSON.stringify({ [workspaceRef.toUpperCase()]: { model: 'model-a', origin: 'https://model.test' } }),
      workspaceRef.toUpperCase()],
    ['workspace not 64 characters', 'workspace', JSON.stringify({ abc: { model: 'model-a', origin: 'https://model.test' } }), 'abc'],
    ['an entry from the prototype', 'workspace', '{}', 'constructor'],
  ];
}

async function profileFile(tools, loader) {
  const { modelFor, workspaceModel } = await loader.load('apps/web/src/lib/assistant-model.ts');
  const run = (kind, settings, key) => {
    const name = kind === 'key' ? 'PINLER_CHAT_MODELS' : 'PINLER_CHAT_WORKSPACES';
    const before = process.env[name];
    if (settings === undefined) delete process.env[name];
    else process.env[name] = settings;
    try {
      const profile = kind === 'key' ? modelFor(key) : workspaceModel(key);
      return profile && { endpoint: profile.endpoint.href, model: profile.model };
    } finally {
      if (before === undefined) delete process.env[name];
      else process.env[name] = before;
    }
  };
  return namedCases(tools.file, 'web-chat-model-profiles', ['apps/web/src/lib/assistant-model.ts'], run, profileInputs());
}

export async function webHelperFiles(tools) {
  const loader = await webLoader(tools.oldPath(''));
  const { observationCsv } = await loader.load('apps/web/src/lib/export.ts');
  return {
    'web-sentences': await sentenceFile(tools, loader),
    'web-findings-csv': await namedCases(tools.file, 'web-findings-csv', ['apps/web/src/lib/export.ts'], observationCsv, csvInputs()),
    'web-chat-model-profiles': await profileFile(tools, loader),
  };
}
