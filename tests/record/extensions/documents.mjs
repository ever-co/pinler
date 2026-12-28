// SPDX-License-Identifier: Apache-2.0
// What the old code makes of research pack files and report definition files: the shipped packs, every refusal of a
// document, the project fields filled into a check, and which project a pack matches.
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fixSentence, issuesOf, technicalList } from './sentences.mjs';

const providerFiles = 'packages/providers/dist/';

// A path of the folder of this run reads as <folder>, so the sentence of a missing file is the same in every run.
function portable(message, folder) {
  const marks = [folder, folder.replaceAll('\\', '/'), folder.replaceAll('\\', '\\\\')];
  let text = message;
  for (const mark of marks) text = text.split(mark).join('<folder>');
  return text.replace(/<folder>[^'"\s]*/g, (path) => path.replaceAll('\\\\', '/').replaceAll('\\', '/'));
}

const packLabels = { schemaVersion: 'Schema version', id: 'ID', revision: 'Revision', name: 'Name', description: 'Description',
  category: 'Category', market: 'Market', language: 'Language', checks: 'Checks', kind: 'Kind', providerId: 'Provider',
  capability: 'Operation', input: 'Input' };

// `checks.0.input.url` reads "Check 1, input url".
function packLabelOf(path) {
  if (!path.length) return 'Research pack';
  const isCheck = path[0] === 'checks' && typeof path[1] === 'number';
  if (!isCheck) return packLabels[path[0]] ?? String(path[0]);
  const rest = path.slice(2);
  const check = 'Check ' + (path[1] + 1);
  if (!rest.length) return check;
  if (rest[0] === 'input' && rest.length > 1) return check + ', input ' + rest[1];
  return check + ', ' + (packLabels[rest[0]] ?? String(rest[0])).toLowerCase();
}

// Refusals that come from the file system or the JSON reader say nothing a person can act on; the port says which
// file and what to do.
function readerFix(error, what) {
  if (error.code === 'ENOENT') return { sentence: 'The ' + what + ' file cannot be found: check the path in the setting.', why: 'the old refusal is the message of the file system' };
  if (error instanceof SyntaxError) return { sentence: 'The ' + what + ' file is not valid JSON.', why: 'the old refusal is the message of the JSON reader' };
  return undefined;
}

function refusal(error, folder, what) {
  const answer = { error: portable(error.message, folder) };
  const issues = issuesOf(error);
  if (issues) {
    answer.issues = issues;
    answer.fix = { sentence: fixSentence(issues, packLabelOf), why: technicalList };
  }
  const fix = readerFix(error, what);
  if (fix) answer.fix = fix;
  if (error.constructor !== Error) answer.type = error.constructor.name;
  return answer;
}

async function attemptIn(folder, act, what) {
  try {
    return { output: await act() };
  } catch (error) {
    return refusal(error, folder, what);
  }
}

const check = { id: 'store', name: '{{name}} audit', kind: 'page', providerId: 'page-audit', capability: 'audit',
  input: { url: 'https://{{domain}}', maxPages: 1 } };
const pack = { schemaVersion: 1, id: 'sample-pack', revision: 2, name: 'Store', category: 'industry',
  description: 'Track the shop homepage.', checks: [check] };
const withCheck = (changes) => ({ ...pack, checks: [{ ...check, ...changes }] });
const without = (value, member) => Object.fromEntries(Object.entries(value).filter(([name]) => name !== member));

// [what is wrong, the document]. The first nine are the cases of the old test `packs`.
function packDocuments() {
  return [
    ['a valid pack', pack],
    ['the id of a shipped pack', { ...pack, id: 'retail-discovery' }],
    ['schema version 2', { ...pack, schemaVersion: 2 }],
    ['a locale pack without language or market', { ...pack, category: 'locale' }],
    ['the same check twice', { ...pack, checks: [check, check] }],
    ['an unknown operation', withCheck({ capability: 'missing' })],
    ['an unknown project field', withCheck({ name: '{{tenantKey}}' })],
    ['text in a number field', withCheck({ input: { maxPages: 'three' } })],
    ['a select value that does not exist', withCheck({ input: { discovery: 'invalid' } })],
    ['a required field missing', withCheck({ providerId: 'serpapi', capability: 'rank', input: {} })],
    ['a project field with spaces', withCheck({ name: '{{ domain }} audit' })],
    ['a project field left open', withCheck({ name: '{{domain audit' })],
    ['a project field closed only', withCheck({ name: 'domain}} audit' })],
    ['every project field', withCheck({ name: '{{name}} {{domain}} {{market}} {{language}}' })],
    ['a field the operation does not have', withCheck({ input: { url: 'https://{{domain}}', depth: 2 } })],
    ['a number in a text field', withCheck({ input: { url: 7 } })],
    ['an empty text value', withCheck({ input: { url: '' } })],
    ['a value of 2,000 characters', withCheck({ input: { url: 'https://{{domain}}/' + 'a'.repeat(1981) } })],
    ['a value of 2,001 characters', withCheck({ input: { url: 'https://{{domain}}/' + 'a'.repeat(1982) } })],
    ['an input name with a capital first', withCheck({ input: { Url: 'https://{{domain}}' } })],
    ['an extra member of the pack', { ...pack, owner: 'someone' }],
    ['an extra member of a check', withCheck({ note: 'extra' })],
    ['an id of 64 characters', { ...pack, id: 'p' + 'a'.repeat(63) }],
    ['an id of 65 characters', { ...pack, id: 'p' + 'a'.repeat(64) }],
    ['an id with a capital', { ...pack, id: 'Sample' }],
    ['revision 0', { ...pack, revision: 0 }],
    ['revision 1.5', { ...pack, revision: 1.5 }],
    ['a name of 160 characters', { ...pack, name: 'n'.repeat(160) }],
    ['a name of 161 characters', { ...pack, name: 'n'.repeat(161) }],
    ['a blank name', { ...pack, name: '   ' }],
    ['a description of 480 characters', { ...pack, description: 'd'.repeat(480) }],
    ['a description of 481 characters', { ...pack, description: 'd'.repeat(481) }],
    ['market in small letters', { ...pack, market: 'es' }],
    ['market of three letters', { ...pack, market: 'ESP' }],
    ['language with a region', { ...pack, language: 'es-ES' }],
    ['language with a region in small letters', { ...pack, language: 'es-es' }],
    ['language of three letters', { ...pack, language: 'ast' }],
    ['a locale pack with a market only', { ...pack, category: 'locale', market: 'ES' }],
    ['no check', { ...pack, checks: [] }],
    ['40 checks', { ...pack, checks: Array.from({ length: 40 }, (_, at) => ({ ...check, id: 'check-' + at })) }],
    ['41 checks', { ...pack, checks: Array.from({ length: 41 }, (_, at) => ({ ...check, id: 'check-' + at })) }],
    ['a pack that names an operator provider', withCheck({ providerId: 'g22-operator', capability: 'measure', input: { size: 3 } })],
    ['no checks member', without(pack, 'checks')],
    ['a list in place of a pack', [pack]],
  ];
}

const operatorManifest = { id: 'g22-operator', operations: { measure: { description: 'Measure', fields: [
  { name: 'size', label: 'Size', type: 'number', required: true }] } } };

async function packCases(index, folder) {
  const manifests = [...index.listProviders(), operatorManifest];
  const cases = [];
  for (const [what, document] of packDocuments()) {
    const file = join(folder, 'pack.json');
    await writeFile(file, JSON.stringify(document));
    cases.push({ what, document, ...(await attemptIn(folder, () => index.loadResearchPacks(manifests, file).slice(2), 'research pack')) });
  }
  const second = join(folder, 'second.json');
  await writeFile(second, JSON.stringify({ ...pack, revision: 3 }));
  await writeFile(join(folder, 'broken.json'), '{"schemaVersion": 1,');
  const lists = [
    ['two files with the same pack id', join(folder, 'pack.json') + ',' + second],
    ['a relative path', 'relative/pack.json'],
    ['a missing file', join(folder, 'missing.json')],
    ['broken JSON', join(folder, 'broken.json')],
    ['an empty setting', ''],
    ['commas and spaces only', ' , ,'],
  ];
  await writeFile(join(folder, 'pack.json'), JSON.stringify(pack));
  for (const [what, setting] of lists) {
    const shown = portable(setting, folder);
    cases.push({ what, setting: shown, ...(await attemptIn(folder, () => index.loadResearchPacks(manifests, setting).slice(2), 'research pack')) });
  }
  return cases;
}

const projects = [
  { name: 'Shop', domain: 'shop.example.test', market: 'US', language: 'en' },
  { name: 'Tienda', domain: 'tienda.example.test', market: 'ES', language: 'es' },
  { name: 'Tienda', domain: 'tienda.example.test', market: 'ES', language: 'es-ES' },
  { name: 'Tienda', domain: 'tienda.example.test', market: 'MX', language: 'es' },
  { name: 'Boutique', domain: 'boutique.example.test', market: 'FR', language: 'fr' },
  { name: 'Shop', domain: 'shop.example.test', market: 'GB', language: 'en-GB' },
];

function matchCases(index, packs) {
  return packs.flatMap((one) => projects.map((project) => ({ pack: one.id, project, matches: index.packMatchesProject(one, project) })));
}

function fillCases(index) {
  const checks = [
    check,
    { ...check, name: '{{domain}} {{market}} {{language}} {{name}}', input: { keyword: '{{domain}} {{domain}}', maxPages: 2 } },
    { ...check, name: 'No field', input: { url: 'https://example.test' } },
    { ...check, name: '{{tenantKey}}' },
    { ...check, input: { url: '{{ domain }}' } },
  ];
  const project = { name: 'Café Ünïcode 東京', domain: 'cafe.example.test', market: 'JP', language: 'ja' };
  return checks.map((one) => {
    try {
      return { check: one, project, output: index.resolvePackCheck(one, project) };
    } catch (error) {
      return { check: one, project, error: error.message };
    }
  });
}

function definitionDocuments() {
  const valid = { version: 1, id: 'source-gaps', title: 'Source gaps', description: 'Questions without a project citation.',
    capability: 'answer-citation-evidence', groupBy: 'question-engine', include: ['competing-no-owned', 'owned-cited'] };
  const buckets = ['competing-no-owned', 'owned-cited', 'other-sources', 'empty-list', 'partial-list', 'missing-list',
    'unattributed', 'no-answer'];
  return [
    ['a valid definition', valid],
    ['the id of the built-in definition', { ...valid, id: 'answer-topic-gaps' }],
    ['a list', [valid]],
    ['null', null],
    ['a text', 'definition'],
    ['an extra member', { ...valid, owner: 'someone' }],
    ['version 2', { ...valid, version: 2 }],
    ['an id of one letter', { ...valid, id: 's' }],
    ['an id of 64 characters', { ...valid, id: 's' + 'a'.repeat(63) }],
    ['an id of 65 characters', { ...valid, id: 's' + 'a'.repeat(64) }],
    ['a title of 100 characters', { ...valid, title: 't'.repeat(100) }],
    ['a title of 101 characters', { ...valid, title: 't'.repeat(101) }],
    ['a blank title', { ...valid, title: '  ' }],
    ['a description of 500 characters', { ...valid, description: 'd'.repeat(500) }],
    ['a description of 501 characters', { ...valid, description: 'd'.repeat(501) }],
    ['another capability', { ...valid, capability: 'rank' }],
    ['grouped by engine', { ...valid, groupBy: 'engine' }],
    ['grouped by question', { ...valid, groupBy: 'question' }],
    ['no bucket', { ...valid, include: [] }],
    ['a bucket twice', { ...valid, include: ['owned-cited', 'owned-cited'] }],
    ['an unknown bucket', { ...valid, include: ['owned-cited', 'cited-everywhere'] }],
    ['all eight buckets', { ...valid, include: buckets }],
    ['all eight buckets in reverse', { ...valid, include: [...buckets].reverse() }],
    ['a member missing', without(valid, 'groupBy')],
  ];
}

async function definitionCases(reports, folder) {
  const cases = [{ what: 'nothing set', ...(await attemptIn(folder, () => [...reports.loadReports('').values()], 'report definition')) }];
  for (const [what, document] of definitionDocuments()) {
    await writeFile(join(folder, 'definition.json'), JSON.stringify(document));
    const outcome = await attemptIn(folder, () => [...reports.loadReports('definition.json').values()].slice(1), 'report definition');
    cases.push({ what, document, setting: 'definition.json', ...outcome });
  }
  await writeFile(join(folder, 'definition.json'), JSON.stringify(definitionDocuments()[0][1]));
  await writeFile(join(folder, 'broken.json'), '{"version": 1,');
  const lists = [
    ['the same definition in two files', 'definition.json, ' + join(folder, 'definition.json')],
    ['an absolute path', join(folder, 'definition.json')],
    ['a missing file', 'missing.json'],
    ['broken JSON', 'broken.json'],
    ['commas and spaces only', ' , ,'],
  ];
  for (const [what, setting] of lists) {
    const shown = portable(setting, folder);
    const outcome = await attemptIn(folder, () => [...reports.loadReports(setting).values()].slice(1), 'report definition');
    cases.push({ what, setting: shown, ...outcome });
  }
  return cases;
}

export async function documents({ old }) {
  const index = await old(providerFiles + 'index.js');
  const reports = await old('apps/api/dist/report-definitions.js');
  const sdk = await old('packages/plugin-sdk/dist/index.js');
  const shipped = index.loadResearchPacks(index.listProviders(), '');
  // The old report loader reads a relative path from the folder the server runs in.
  const folder = await mkdtemp(join(tmpdir(), 'g22-documents-'));
  const started = process.cwd();
  process.chdir(folder);
  try {
    return {
      shippedPacks: shipped,
      packs: await packCases(index, folder),
      matches: matchCases(index, shipped),
      filled: fillCases(index),
      citationBuckets: sdk.citationBuckets,
      builtInDefinitions: [...reports.loadReports('').values()],
      definitions: await definitionCases(reports, folder),
    };
  } finally {
    process.chdir(started);
    await rm(folder, { recursive: true, force: true });
  }
}
