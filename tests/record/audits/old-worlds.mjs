// SPDX-License-Identifier: Apache-2.0
// The audits the two old API tests stored (`apps/api/test/audit-history.test.mjs`, `audit-campaign.test.mjs`), with the
// same inputs, findings and times. Only the ids are fixed here, where the old tests drew them at random.
import { idFor, withStandingTimer } from './old-app.mjs';

const historyHome = 'https://example.org/';
const skipped = historyHome + 'guide';

function historyRuns() {
  const obs = (label, value, url = historyHome) => ({ kind: 'audit', label, value, url, details: { method: 'http' } });
  const finding = (title, evidence) => ({ title, reason: 'Recorded page check.', evidence });
  const cover = (urls, extra) => ({ kind: 'audit-coverage', label: 'Discovered pages inspected', value: urls.length,
    details: { inspectedUrls: urls, attempts: [], reasons: extra ? ['Page limit reached.'] : [], remaining: extra ? 1 : 0 } });
  const sitemap = { kind: 'sitemap-coverage', label: 'Sitemap discovery coverage', value: 'complete',
    details: { discoveredPages: [{ url: historyHome }, { url: skipped }], reasons: [] } };
  const save = (name, createdAt, observations, recommendations, changes = {}) => ({ name, createdAt, observations,
    recommendations, input: { url: historyHome, discovery: 'sitemaps', maxPages: 2 }, series: 'same', status: 'completed',
    project: 'project', ...changes });
  return [
    save('before', '2025-02-01T23:59:59.000Z', [obs('Page title', null), obs('Meta description', null, skipped),
      obs('Page title', 'Guide', skipped), obs('Conditional rule check', 'finding'), cover([historyHome, skipped], false), sitemap],
    [finding('Review title', [0]), finding('Review guide', [1]), finding('Review conditional rule', [3]),
      finding('Review related pages', [0, 2])]),
    save('after', '2025-02-02T00:00:00.000Z', [obs('Page title', 'Handbook'), obs('Primary headings', 0), cover([historyHome], true),
      sitemap], [finding('Review headings', [1])]),
    save('failed', '2025-02-03T00:00:00.000Z', [], [], { status: 'failed' }),
    save('different', '2025-02-04T00:00:00.000Z', [], [], { series: 'different' }),
    save('other', '2025-02-04T00:00:00.000Z', [], [], { project: 'foreign' }),
  ];
}

export function oldHistoryWorld() {
  const scope = 'old-audit-history';
  const projects = [
    { name: 'project', id: idFor(scope, 'project'), tenant: 'alpha', title: 'Archive', domain: 'example.org' },
    { name: 'foreign', id: idFor(scope, 'foreign'), tenant: 'beta', title: 'Other archive', domain: 'example.org' },
  ];
  const pairs = [['before', 'after'], ['before', 'different']];
  return { scope, from: 'apps/api/test/audit-history.test.mjs', projects, runs: historyRuns(), pairs };
}

const campaignHome = 'https://example.org/';

function campaignRuns() {
  const observation = (label, value, url = campaignHome) => ({ kind: 'audit', label, value, url });
  const finding = (title, evidence) => ({ title, reason: 'Recorded inspection', evidence });
  const save = (name, createdAt, overrides = {}) => ({ name, createdAt, project: 'project', providerId: 'page-audit',
    input: {}, series: 'recorded', status: 'completed', observations: [], recommendations: [], ...overrides });
  const others = Array.from({ length: 128 }, (_, index) => save('other ' + (index + 1), '2026-03-02 05:00:00.000950+00',
    { input: { maxPages: 2 } }));
  return [
    save('anchor', '2026-03-08T00:00:00.000Z', { input: { url: 'https://EXAMPLE.org:443/#campaign', maxPages: '1' } }),
    save('outside', '2026-02-28T23:59:59.999Z'),
    save('before', '2026-03-01T00:00:00.000Z', {
      observations: [observation('Page title', 'Guide'), observation('Primary headings', 1), observation('Meta description', null),
        observation('Conditional check', 'issue')],
      recommendations: [finding('Add a description', [2]), finding('Review condition', [3])] }),
    save('missed', '2026-03-02T00:00:00.000Z', { status: 'failed' }),
    save('after', '2026-03-03T00:00:00.000Z', {
      observations: [observation('Page title', 'Guide'), observation('Primary headings', 0), observation('Meta description', 'Summary')],
      recommendations: [finding('Add a heading', [1])] }),
    save('disjoint', '2026-03-04T00:00:00.000Z', { observations: [observation('Page title', 'Other', campaignHome + 'other')] }),
    save('empty', '2026-03-05T00:00:00.000Z'),
    save('running', '2026-03-06T00:00:00.000Z', { status: 'running' }),
    save('queued', '2026-03-06T00:00:00.000Z', { status: 'queued' }),
    save('foreign audit', '2026-03-01T00:00:00.000Z', { project: 'foreign' }),
    save('sibling audit', '2026-03-01T00:00:00.000Z', { project: 'sibling' }),
    save('other provider', '2026-03-01T00:00:00.000Z', { providerId: 'another-provider' }),
    save('ambiguous', '2026-03-01T00:00:00.000Z', { input: { discovery: 'unrecognized' } }),
    save('malformed', '2026-03-01T00:00:00.000Z', { input: { html: null } }),
    save('no series', '2026-03-01T00:00:00.000Z', { series: '' }),
    save('hidden', '2026-03-02 05:00:00.000801+00', { status: 'failed' }),
    ...others,
  ];
}

export function oldCampaignWorld() {
  const scope = 'old-audit-campaign';
  const projects = [
    { name: 'project', id: idFor(scope, 'project'), tenant: 'alpha', title: 'Campaign archive', domain: 'example.org' },
    { name: 'foreign', id: idFor(scope, 'foreign'), tenant: 'beta', title: 'Campaign archive', domain: 'example.org' },
    { name: 'sibling', id: idFor(scope, 'sibling'), tenant: 'alpha', title: 'Campaign archive', domain: 'example.org' },
  ];
  const pairs = [['outside', 'before'], ['before', 'after'], ['after', 'disjoint'], ['disjoint', 'empty'], ['hidden', 'other 1']];
  // The 128 runs of another scope are alike: the first stands for them.
  const recorded = (name) => !name.startsWith('other ') || name === 'other 1';
  return { scope, from: 'apps/api/test/audit-campaign.test.mjs', projects, runs: campaignRuns(), pairs, recorded };
}

// The first test of `audit-history.test.mjs` (lines 10 to 33): structured page evidence of a snapshot audit, before and
// after four changes, run through the old page audit. The old test handed `start` to the record; a stored run gives it
// as `url` of its input.
export async function oldStructuredWorld(tools) {
  const { runProvider } = await tools.old('packages/providers/dist/index.js');
  const domain = 'publisher.example';
  const url = 'https://' + domain + '/';
  const first = { '@type': 'Article', headline: 'First', datePublished: '2026-10-01' };
  const second = { '@type': 'Article', headline: 'Second' };
  const variants = [
    ['before', [first, second]],
    ['only the first item (unknown)', [first]],
    ['another article at the same position (unknown)', [first, { ...first, headline: 'Another article at the same position' }]],
    ['an uninterpreted value (unknown)', [first, { ...second, datePublished: { '@value': '2026-10-02' } }]],
    ['the second item with its date (no-longer-reported)', [first, { ...second, datePublished: '2026-10-02' }]],
  ];
  const runs = [];
  for (const [index, [name, items]] of variants.entries()) {
    const html = '<h1>Guide</h1><script type="application/ld+json">' +
      JSON.stringify({ '@context': 'https://schema.org', '@graph': items }) + '</script>';
    const input = { html, pageRule: 'structured-page-evidence' };
    const context = { domain, language: 'en', market: 'US' };
    const result = await withStandingTimer(() => runProvider('page-audit', 'audit', input, context));
    runs.push({ name, input: { ...input, url }, series: 'sample', status: 'completed', observations: result.observations,
      recommendations: result.recommendations, createdAt: new Date(Date.UTC(2026, 9, 1 + index)).toISOString() });
  }
  const projects = [{ name: 'project', id: idFor('old-structured-page', 'project'), tenant: 'alpha', title: 'Structured page',
    domain }];
  const pairs = variants.slice(1).map(([name]) => ['before', name]);
  return { scope: 'old-structured-page', from: 'apps/api/test/audit-history.test.mjs:10-33', projects, runs, pairs };
}

// Stores a world: its projects, then its runs with ids made from their names.
export async function storeWorld(session, world, { insertProject, insertRun }) {
  const ids = Object.fromEntries(world.projects.map((project) => [project.name, project.id]));
  for (const project of world.projects) {
    await insertProject(session.raw, { id: project.id, tenant: project.tenant, name: project.title, domain: project.domain });
  }
  const runIds = {};
  for (const run of world.runs) {
    const id = idFor(world.scope, 'run ' + run.name);
    runIds[run.name] = id;
    await insertRun(session.raw, { ...run, id, projectId: ids[run.project ?? 'project'] });
  }
  return { projects: ids, runs: runIds };
}

// What a world holds, for the file: projects and runs with their ids, as the old tables kept them.
export function worldText(world, stored) {
  const projects = world.projects.map((project) => ({ id: project.id, tenant: project.tenant, name: project.title,
    domain: project.domain }));
  const runs = world.runs.map(({ project = 'project', ...run }) => ({ id: stored.runs[run.name], projectId: stored.projects[project],
    ...run }));
  return { projects, runs };
}
