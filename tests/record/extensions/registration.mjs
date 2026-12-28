// SPDX-License-Identifier: Apache-2.0
// What the old registries refuse and how they treat what an operator adds: providers, writing models, page rules and
// recommendation rules; the refusals around a run; the checks the host makes on what a rule returns.
import { attempt } from './separate.mjs';

const providerFiles = 'packages/providers/dist/';
const context = { domain: 'shop.example.test', market: 'US', language: 'en' };
const empty = async () => ({ observations: [], recommendations: [] });
const operation = { description: 'Measure', fields: [] };

const provider = (changes = {}) => ({ version: 1, id: 'g22-measure', name: 'Measure', configured: () => true, run: empty,
  operations: { measure: operation }, ...changes });
const without = (value, member) => Object.fromEntries(Object.entries(value).filter(([name]) => name !== member));

// [what is wrong, the manifest]
function providerManifests() {
  const perCall = { measure: { ...operation, metering: 'per-call', metered: true } };
  return [
    ['nothing', null],
    ['a text', 'provider'],
    ['version 2', provider({ version: 2 })],
    ['version "1" as text', provider({ version: '1' })],
    ['no version', without(provider(), 'version')],
    ['id of one letter', provider({ id: 'a' })],
    ['id of two letters', provider({ id: 'g2' })],
    ['id of 64 characters', provider({ id: 'g' + '2'.repeat(63) })],
    ['id of 65 characters', provider({ id: 'g' + '3'.repeat(64) })],
    ['id with a capital', provider({ id: 'G22-measure' })],
    ['id with an underscore', provider({ id: 'g22_measure' })],
    ['id with an accented letter', provider({ id: 'g22-caf\u00e9' })],
    ['id that starts with a digit', provider({ id: '22-measure' })],
    ['id with a trailing line break', provider({ id: 'g22-break\n' })],
    ['name that is a number', provider({ id: 'g22-name', name: 7 })],
    ['empty name', provider({ id: 'g22-empty-name', name: '' })],
    ['no run', without(provider({ id: 'g22-no-run' }), 'run')],
    ['no configured', without(provider({ id: 'g22-no-configured' }), 'configured')],
    ['no operations', without(provider({ id: 'g22-no-operations' }), 'operations')],
    ['no operation in the list', provider({ id: 'g22-none', operations: {} })],
    ['a built-in id', provider({ id: 'serpapi' })],
    ['a built-in id and version 2', provider({ id: 'serpapi', version: 2 })],
    ['per call without metered', provider({ id: 'g22-unmetered', operations: { measure: { ...operation, metering: 'per-call' } } })],
    ['per call without a call estimate', provider({ id: 'g22-unplanned', operations: perCall })],
    ['a built-in id, per call without a call estimate', provider({ id: 'searchapi', operations: perCall })],
    ['a valid operator provider', provider()],
    ['the same operator provider again', provider()],
    ['a valid per-call provider', provider({ id: 'g22-planned', operations: perCall, planMeteredCalls: () => 1 })],
  ];
}

const writer = (changes = {}) => ({ version: 1, id: 'g22-writer', name: 'Writer', credentialFields: [], configured: () => true,
  complete: async () => ({ text: '{}' }), ...changes });

function writerManifests() {
  return [
    ['nothing', null],
    ['version 2', writer({ version: 2 })],
    ['id of one letter', writer({ id: 'w' })],
    ['id of 65 characters', writer({ id: 'w' + '1'.repeat(64) })],
    ['id with an accented letter', writer({ id: 'g22-\u00e9crivain' })],
    ['name that is a number', writer({ name: 7 })],
    ['credential fields not a list', writer({ credentialFields: {} })],
    ['no configured', without(writer(), 'configured')],
    ['no complete', without(writer(), 'complete')],
    ['the built-in id', writer({ id: 'claude' })],
    ['a valid operator writer', writer()],
    ['the same operator writer again', writer()],
  ];
}

const pageRule = (changes = {}) => ({ version: 1, id: 'g22-page-rule', inspect: () => [], ...changes });

function pageRuleManifests() {
  return [
    ['nothing', null],
    ['no inspect', without(pageRule(), 'inspect')],
    ['opt-in as text', pageRule({ optIn: 'yes' })],
    ['opt-in as null', pageRule({ optIn: null })],
    ['version 2', pageRule({ version: 2 })],
    ['id of one letter', pageRule({ id: 'r' })],
    ['id of two letters', pageRule({ id: 'rr' })],
    ['id of 300 characters', pageRule({ id: 'r' + 'x'.repeat(299) })],
    ['id with a capital', pageRule({ id: 'G22-rule' })],
    ['id with an accented letter', pageRule({ id: 'g22-r\u00e8gle' })],
    ['the built-in id answer-structure', pageRule({ id: 'answer-structure' })],
    ['a recommendation rule id', pageRule({ id: 'broken-inbound-links' })],
    ['a valid opt-in rule', pageRule({ id: 'g22-opt-in', optIn: true })],
    ['a valid rule that always runs', pageRule({ id: 'g22-always', optIn: false })],
    ['the same rule again', pageRule({ id: 'g22-always' })],
  ];
}

const recommendationRule = (changes = {}) => ({ version: 1, id: 'g22-advice', evaluate: () => [], ...changes });

function recommendationManifests() {
  return [
    ['nothing', null],
    ['no evaluate', without(recommendationRule(), 'evaluate')],
    ['version 2', recommendationRule({ version: 2 })],
    ['id of one letter', recommendationRule({ id: 'a' })],
    ['the built-in id', recommendationRule({ id: 'broken-inbound-links' })],
    ['a page rule id', recommendationRule({ id: 'answer-structure' })],
    ['a valid operator rule', recommendationRule()],
  ];
}

async function register(cases, act) {
  const lines = [];
  for (const [what, manifest] of cases) lines.push({ what, ...(await attempt(() => act(manifest) ?? 'registered')) });
  return lines;
}

async function runRefusals(index) {
  const runs = [
    ['an unknown provider', () => index.runProvider('g22-nobody', 'answers', {}, context)],
    ['an unknown operation', () => index.runProvider('serpapi', 'videos-of-cats', {}, context)],
    ['an operation named constructor', () => index.runProvider('serpapi', 'constructor', {}, { ...context, credentials: { apiKey: 'g22' } })],
    ['an unconfigured provider with an empty saved set', () => index.runProvider('serpapi', 'rank', {}, { ...context, credentials: {} })],
    ['an unconfigured provider with nothing saved', () => index.runProvider('serpapi', 'rank', {}, context)],
    ['an unknown and unconfigured provider', () => index.runProvider('g22-nobody', 'rank', {}, { ...context, credentials: {} })],
    ['describe an unknown provider', () => index.describeProvider('g22-nobody')],
    ['describe an unknown writer', () => index.describeWriter('g22-nobody')],
    ['run an unknown writer', () => index.runWriter('g22-nobody', { messages: [], maxTokens: 1, schema: {} }, {})],
    ['run Claude with an empty saved set', () => index.runWriter('claude', { messages: [], maxTokens: 1, schema: {} }, { credentials: {} })],
    ['run Claude with a blank key', () => index.runWriter('claude', { messages: [], maxTokens: 1, schema: {} }, { credentials: { apiKey: '' } })],
    ['the plan of an unknown provider', () => index.planMetering('g22-nobody', 'answers', {})],
  ];
  const lines = [];
  for (const [what, act] of runs) lines.push({ what, ...(await attempt(act)) });
  return lines;
}

// The host checks what a recommendation rule returns, rule after rule.
async function evidenceChecks(rules) {
  const observations = [{ kind: 'link-metric', label: 'broken backlinks', value: 3 }, { kind: 'note', label: 'Second', value: 1 }];
  const answers = [
    ['no evidence', []], ['evidence -1', [-1]], ['evidence 1.5', [1.5]], ['evidence past the end', [2]],
    ['evidence as text', ['0']], ['evidence 0 and 1', [0, 1]], ['evidence 1', [1]],
  ];
  const lines = [];
  for (const [what, evidence] of answers) {
    const result = { observations: structuredClone(observations), recommendations: [] };
    const rule = { version: 1, id: 'g22-evidence-' + lines.length, evaluate: () => [{ title: 'Look', reason: 'Because', evidence }] };
    rules.registerRecommendationRule(rule);
    lines.push({ what, ...(await attempt(() => rules.applyRecommendations(result, context))) });
    rules.recommendationRules.delete(rule.id);
  }
  rules.registerRecommendationRule({ version: 1, id: 'g22-first', evaluate: () => [{ title: 'First', reason: 'One', evidence: [0] }] });
  rules.registerRecommendationRule({ version: 1, id: 'g22-second', evaluate: (result) =>
    [{ title: 'Second saw ' + result.recommendations.map(({ title }) => title).join(' and '), reason: 'Two', evidence: [1] }] });
  const result = { observations: structuredClone(observations), recommendations: [] };
  lines.push({ what: 'a later rule sees what an earlier one added', ...(await attempt(() => rules.applyRecommendations(result, context))) });
  rules.recommendationRules.delete('g22-first');
  rules.recommendationRules.delete('g22-second');
  return lines;
}

// What the host writes into a finding, and when it stops: opt-in rules, the page limit of 512, the method of the page.
async function pageRuleHost(rules) {
  const findings = (count) => Array.from({ length: count }, (_, at) => ({
    observation: { kind: 'g22-finding', label: 'Finding ' + at, value: at, url: 'https://rule.example.test/own', details: { rule: 'own', method: 'own', extra: at } },
    ...(at === 0 && { action: { title: 'Act', reason: 'Because', priority: 'low' } }),
  }));
  let size = 1;
  rules.registerPageRule({ version: 1, id: 'g22-sized', inspect: () => findings(size) });
  rules.registerPageRule({ version: 1, id: 'g22-chosen', optIn: true, inspect: () => findings(1) });
  const sample = (method) => ({ html: '<main><h2>Why?</h2></main>', url: 'https://shop.example.test/page', method, context });
  const lines = [];
  for (const [what, count, method, selected] of [
    ['one finding, nothing chosen', 1, 'http', undefined],
    ['one finding, the opt-in rule chosen', 1, 'http', 'g22-chosen'],
    ['one finding, another rule chosen', 1, 'http', 'structured-page-evidence'],
    ['510 findings of a fetched page', 510, 'http', undefined],
    ['511 findings of a fetched page', 511, 'http', undefined],
    ['512 findings of a fetched page', 512, 'http', undefined],
    ['511 findings of a fetched page and the opt-in rule', 511, 'http', 'g22-chosen'],
    ['600 findings of a pasted page', 600, 'snapshot', undefined],
  ]) {
    size = count;
    const result = { observations: [], recommendations: [] };
    const outcome = await attempt(async () => {
      await rules.inspectPage(sample(method), result, selected);
      return { observations: result.observations.length, first: result.observations.slice(0, 3), recommendations: result.recommendations };
    });
    lines.push({ what, ...outcome });
  }
  rules.pageRules.delete('g22-sized');
  rules.pageRules.delete('g22-chosen');
  return lines;
}

export async function registration({ old }) {
  const index = await old(providerFiles + 'index.js');
  const rules = await old(providerFiles + 'rules.js');
  const before = await runRefusals(index);
  const providers = await register(providerManifests(), (manifest) => index.registerProvider(manifest));
  const writers = await register(writerManifests(), (manifest) => index.registerWriter(manifest));
  const pageRules = await register(pageRuleManifests(), (manifest) => index.registerPageRule(manifest));
  const recommendationRules = await register(recommendationManifests(), (manifest) => index.registerRecommendationRule(manifest));
  const order = {
    providers: index.listProviders().map(({ id }) => id),
    writers: index.listWriters().map(({ id }) => id),
    pageRules: [...rules.pageRules.keys()],
    optionalPageRules: rules.optionalPageRuleIds(),
    auditPageRuleOptions: index.describeProvider('page-audit').operations.audit.fields.find(({ name }) => name === 'pageRule').options,
    recommendationRules: [...rules.recommendationRules.keys()],
  };
  rules.recommendationRules.delete('g22-advice');
  return {
    runs: before, providers, writers, pageRules, recommendationRules, order,
    evidence: await evidenceChecks(rules), pageRuleHost: await pageRuleHost(rules),
  };
}
