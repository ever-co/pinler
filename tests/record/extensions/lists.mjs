// SPDX-License-Identifier: Apache-2.0
// What the old registries list: providers with every operation, field, label, option and credential field; writing
// models; page and recommendation rules; the named limits; and when each provider calls itself configured.
const providerFiles = 'packages/providers/dist/';

// The members of an old object that are data. Functions are named, so a list shows which ones a manifest has.
function dataOf(value) {
  const members = Object.entries(value).filter(([, member]) => typeof member !== 'function');
  const functions = Object.entries(value).filter(([, member]) => typeof member === 'function').map(([name]) => name);
  return { ...Object.fromEntries(members), functions };
}

export async function registries({ old }) {
  const index = await old(providerFiles + 'index.js');
  const rules = await old(providerFiles + 'rules.js');
  const sdk = await old('packages/plugin-sdk/dist/index.js');
  return {
    providers: index.listProviders(),
    writers: index.listWriters(),
    pageRules: [...rules.pageRules.values()].map(dataOf),
    optionalPageRules: rules.optionalPageRuleIds(),
    recommendationRules: [...rules.recommendationRules.values()].map(dataOf),
    defaultClaudeModel: index.defaultClaudeModel,
    maxAuditPages: sdk.maxAuditPages,
  };
}

export async function limits({ old }) {
  const index = await old(providerFiles + 'index.js');
  const budget = await old(providerFiles + 'audit-budget.js');
  const sitemaps = await old(providerFiles + 'sitemaps.js');
  const crawler = await old(providerFiles + 'crawler.js');
  const resolve = await old(providerFiles + 'searchapi-resolve.js');
  const structured = await old(providerFiles + 'structured-page.js');
  const serpapi = await old(providerFiles + 'serpapi.js');
  return {
    'audit-budget.ts auditLimits': budget.auditLimits,
    'sitemaps.ts discoveryLimits': sitemaps.discoveryLimits,
    'sitemaps.ts hubPages': sitemaps.hubPages,
    'crawler.ts maxBytes': crawler.maxBytes,
    'crawler.ts crawlerToken': index.crawlerToken,
    'crawler.ts crawlerUserAgent': index.crawlerUserAgent,
    'searchapi-resolve.ts batchLimit': resolve.batchLimit,
    'structured-page.ts limits': structured.limits,
    'serpapi.ts searchTimeoutMs': serpapi.searchTimeoutMs,
    'dataforseo.ts keywordOverviewLimit': index.keywordOverviewLimit,
    'public-checks.ts publicCheckLimits': index.publicCheckLimits,
  };
}

// The settings each provider reads from the operator's environment when a workspace saved nothing.
const operatorSettings = {
  dataforseo: { DATAFORSEO_LOGIN: 'operator-login', DATAFORSEO_PASSWORD: 'operator-password' },
  serpapi: { SERPAPI_KEY: 'operator-key' },
  searchapi: { SEARCHAPI_API_KEY: 'operator-key' },
  'prism-places': { PRISM_PLACES_API_KEY: 'operator-key', PRISM_PLACES_API_ORIGIN: 'https://places.example.test/' },
  'prism-forums': { PRISM_FORUMS_API_KEY: 'operator-key', PRISM_FORUMS_API_ORIGIN: 'https://forums.example.test/' },
  'brave-answers': { BRAVE_API_KEY: 'operator-key' },
  'exa-answer': { EXA_API_KEY: 'operator-key' },
  'grok-search': { XAI_API_KEY: 'operator-key', XAI_MODEL: 'operator-model' },
  'you-research': { YOU_API_KEY: 'operator-key' },
};

const googleOperator = JSON.stringify({
  'g22-team': { domain: 'shop.example.test', siteUrl: 'sc-domain:shop.example.test', propertyId: '123456',
    accessToken: 'operator-token' },
  'g22-half': { domain: 'shop.example.test', siteUrl: 'https://other.example.test/' },
});

// A value for every credential field, so one field at a time can be left out.
function savedFields(provider) {
  const values = {
    domain: 'shop.example.test', siteUrl: 'sc-domain:shop.example.test', propertyId: '123456', model: 'saved-model',
  };
  return Object.fromEntries(provider.credentialFields.map(({ name }) => [name, values[name] ?? 'saved-' + name]));
}

function withoutOne(fields) {
  return Object.keys(fields).map((left) => {
    const rest = Object.fromEntries(Object.entries(fields).filter(([name]) => name !== left));
    return ['all saved but ' + left, { credentials: rest }];
  });
}

function withSettings(settings, act) {
  const before = Object.fromEntries(Object.keys(settings).map((name) => [name, process.env[name]]));
  Object.assign(process.env, settings);
  try {
    return act();
  } finally {
    for (const [name, value] of Object.entries(before)) {
      if (value === undefined) delete process.env[name];
      else process.env[name] = value;
    }
  }
}

function configuredOf(index, id, context) {
  try {
    return index.describeProvider(id, context).configured;
  } catch (error) {
    return { error: error.message };
  }
}

// When the old code calls a provider configured: nothing saved, an empty set, every field, every field but one, the
// operator's settings alone and under a saved set. The gateways also with an origin that is no public HTTPS origin.
export async function configured({ old }) {
  const index = await old(providerFiles + 'index.js');
  const table = [];
  for (const provider of index.listProviders()) {
    const fields = savedFields(provider);
    const contexts = [
      ['nothing saved, no operator setting', {}],
      ['an empty saved set', { credentials: {} }],
      ['every field saved', { credentials: fields }],
      ...withoutOne(fields),
    ];
    const rows = contexts.map(([label, context]) => ({ label, configured: configuredOf(index, provider.id, context) }));
    const settings = operatorSettings[provider.id] ?? { PINLER_GOOGLE_CONNECTIONS: googleOperator };
    const underSettings = [
      ['operator settings, nothing saved', {}],
      ['operator settings, an empty saved set', { credentials: {} }],
      ['operator settings, the team workspace of the Google map', { tenantId: 'g22-team' }],
      ['operator settings, a half entry of the Google map', { tenantId: 'g22-half' }],
      ['operator settings, a workspace the Google map does not name', { tenantId: 'g22-other' }],
    ];
    for (const [label, context] of underSettings) {
      rows.push({ label, settings: Object.keys(settings), configured: withSettings(settings, () => configuredOf(index, provider.id, context)) });
    }
    table.push({ id: provider.id, rows });
  }
  const origins = ['http://places.example.test/', 'https://places.example.test/path', 'https://user@places.example.test/',
    'https://places.example.test:8443/', 'https://places.example.test/?q=1', 'https://localhost/', 'https://shop.localhost/',
    'https://printer.local/', 'https://203.0.113.9/', 'https://[2001:db8::1]/', 'not an origin', 'https://places.example.test'];
  const gateway = origins.map((origin) => ({
    origin,
    configured: withSettings({ PRISM_PLACES_API_KEY: 'operator-key', PRISM_PLACES_API_ORIGIN: origin },
      () => configuredOf(index, 'prism-places', {})),
  }));
  const broken = withSettings({ PINLER_GOOGLE_CONNECTIONS: '{not json' },
    () => [configuredOf(index, 'search-console', { tenantId: 'g22-team' }), configuredOf(index, 'search-console', {})]);
  return { table, gatewayOrigins: gateway, brokenGoogleMap: { 'team workspace': broken[0], 'no workspace': broken[1] } };
}

// The three lists in one process: loading the old providers takes most of the time.
export async function all(tools) {
  return { registries: await registries(tools), limits: await limits(tools), configured: await configured(tools) };
}
