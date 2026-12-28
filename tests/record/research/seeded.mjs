// SPDX-License-Identifier: Apache-2.0
// A seeded set of 2,000 made-up runs over 13 suppliers and four projects, read through every old figure. The same seed
// gives the same runs; the old queries give the rows. The generator stops when a bucket, a state of a rank or an owner of
// a page occurs fewer than 20 times, so the set always shows each of them.
import { idFor } from './figures.mjs';

const moment = '2026-06-15T12:00:00.000Z';
const at = (seconds) => new Date(Date.parse(moment) - seconds * 1000).toISOString();
const tenant = 'g24';
const scope = 'seeded';
const runCount = 2000;
const least = 20;

const suppliers = ['serpapi', 'dataforseo', 'grok-search', 'brave-answers', 'exa-answer', 'you-research', 'searchapi', 'answer-evidence',
  'page-audit', 'pinler', 'search-console', 'google-analytics', 'structured-page-evidence'];
const domains = ['example.com', 'www.example.org', 'shop.example.net', 'https://www.example.test/'];
const ownHosts = ['example.com', 'www.example.org', 'shop.example.net', 'example.test'];
const competitors = ['rival-a.example', 'rival-b.example', 'rival-c.example'];
const otherHosts = ['news.example', 'www.reviews.example', 'blog.example.net', 'forum.example', 'wiki.example', 'docs.example.org', 'host_bad.example',
  'cdn.example:8443', 'user@mail.example', 'WWW.Upper.Example'];
const questions = ['Who sells tea?', 'Best tea shop near me', 'Which green tea is fresh?', 'Tee kaufen online', 'Où acheter du thé ?', '東京でお茶',
  'Is matcha healthy?', 'Cheapest oolong'];
const engines = ['Engine A', 'Engine B', 'Engine C', 'unknown', '', ' Engine A ', 'n/a'];
const methods = ['search-surface', 'model-api', 'import', 'search-surface', 'model-api'];
const models = ['model-a', 'model-b', 'auto', 'default', 'requested'];
const markets = ['US', 'GB', 'DE', 'unknown'];
const languages = ['en', 'de', 'fr', 'ja', ''];
const seriesPool = ['1', '2', '3', '4', '5', '6'].map((digit) => digit.repeat(64));
const rankStates = ['found', 'not in returned results', 'empty result list', 'partial result list', 'unknown state'];
// Mostly the count of results that goes with each state, sometimes one that does not.
const returnedFor = { 'not in returned results': [8, 10, 3, 0, null, '8'], 'empty result list': [0, 0, 0, 3], 'partial result list': [4, 8, null] };

function writtenTime(random, createdAt) {
  const shift = random.below(3 * 86400) * 1000;
  const time = new Date(Date.parse(createdAt) - shift).toISOString();
  const forms = [time, time, time.replace('Z', '+00:00'), time.replace('T', ' ').replace(/\.\d+Z$/, ' +00:00'), '2026-02-30T10:00:00Z', 'yesterday'];
  return forms[random.below(forms.length)];
}

function link(random, project) {
  const kind = random.below(10);
  const own = ownHosts[project.index];
  if (kind < 2) return { url: 'https://' + own + '/page-' + random.below(6), details: random.below(4) ? { relationship: 'project' } : {} };
  if (kind < 3) return { url: 'https://docs.' + own.replace(/^www\./, '') + '/guide', details: { owned: random.below(2) === 0 } };
  if (kind < 6) {
    const rival = random.pick(competitors);
    const marked = random.below(4) > 0;
    const details = marked ? { relationship: 'competing', owned: false, matchedDomain: rival } : {};
    return { url: 'https://' + (random.below(3) ? '' : 'www.') + rival + '/p' + random.below(5) + (random.below(4) ? '' : '#part'), details };
  }
  return { url: 'https://' + random.pick(otherHosts) + '/item-' + random.below(8), details: {} };
}

const cleanHosts = otherHosts.slice(0, 6);
// Each answer run aims at one bucket in turn, so every bucket shows often; one aim in nine is left to chance.
const answerAims = ['no-answer', 'unattributed', 'partial-list', 'missing-list', 'owned-cited', 'empty-list', 'competing-no-owned', 'other-sources', 'any'];
const rankAims = ['ranked', 'found', 'outside', 'empty', 'partial', 'unknown', 'any'];

function ownLink(random, project) {
  const own = ownHosts[project.index];
  return { url: 'https://' + own + '/page-' + random.below(40), details: random.below(4) ? { relationship: 'project' } : {} };
}

function rivalLink(random) {
  const rival = random.pick(competitors);
  return { url: 'https://' + (random.below(3) ? '' : 'www.') + rival + '/p' + random.below(5) + (random.below(4) ? '' : '#part'),
    details: { relationship: 'competing', owned: false, matchedDomain: rival } };
}

function otherLink(random) {
  return { url: 'https://' + random.pick(cleanHosts) + '/item-' + random.below(8), details: {} };
}

function randomLinks(random, project) {
  return Array.from({ length: random.pick([0, 0, 1, 2, 3, 4]) }, () => link(random, project));
}

// What the run says about cited pages for its aim: the counts it gives, the links, and whether no answer came back.
function citedFor(aim, random, project) {
  const supplied = (value) => [{ value, coverage: 'supplied' }];
  const some = (make, most) => Array.from({ length: random.below(most + 1) }, () => make(random, project));
  if (aim === 'no-answer') return { noAnswer: true, metrics: [], links: [] };
  if (aim === 'partial-list') return { metrics: [{ value: 0, coverage: 'partial' }], links: some(otherLink, 2) };
  if (aim === 'missing-list') return { metrics: random.below(2) ? [] : [{ value: 0, coverage: 'not supplied' }], links: some(link, 2) };
  if (aim === 'owned-cited') return { metrics: supplied(1 + random.below(2)), links: [ownLink(random, project), ...some(link, 2)] };
  if (aim === 'empty-list') return { metrics: supplied(0), links: [] };
  if (aim === 'competing-no-owned') return { metrics: supplied(0), links: [rivalLink(random), ...some(otherLink, 1)] };
  if (aim === 'other-sources') return { metrics: supplied(0), links: [otherLink(random), ...some(otherLink, 2)] };
  if (aim === 'unattributed') return { metrics: random.below(2) ? supplied(0) : [...supplied(0), ...supplied(1)], links: [ownLink(random, project)] };
  const coverage = random.pick(['supplied', 'supplied', 'supplied', 'partial', 'not supplied', undefined]);
  const metrics = random.below(6) ? [{ value: random.pick([0, 0, 0, 1, 2]), coverage }] : [];
  return { noAnswer: random.below(7) === 0, metrics, links: randomLinks(random, project), twice: random.below(5) === 0 };
}

function answerRun(random, base, project, aim) {
  const observations = [];
  const shared = { engine: random.pick(engines), method: random.pick(methods), model: random.pick(models), market: random.pick(markets),
    language: random.pick(languages), ...(random.below(3) ? { modelSource: 'provider' } : {}), ...(random.below(2) ? { marketSource: 'provider', languageSource: 'provider' } : {}) };
  const question = random.pick(questions);
  const receipt = random.below(4) ? { supplierSearchId: 'search-' + random.below(400) } : {};
  const observedAt = random.below(4) ? { observedAt: writtenTime(random, base.createdAt) } : {};
  const details = { prompt: random.below(6) ? question : undefined, ...shared, ...receipt, ...observedAt };
  const cited = citedFor(aim, random, project);
  const anchors = cited.twice ? 2 : 1;
  for (let index = 0; index < anchors; index += 1) {
    if (cited.noAnswer) {
      observations.push({ kind: 'answer-availability', label: question, value: null, details: { ...details, status: 'no answer returned' } });
    } else {
      observations.push({ kind: 'answer', label: question, value: random.below(20) ? 'An answer about tea.' : ' ', details });
    }
  }
  if (random.below(5)) observations.push({ kind: 'mention', label: 'Project', value: random.pick([0, 1, 1, 2, null]), details });
  for (const { value, coverage } of cited.metrics) {
    const elsewhere = aim === 'any' && random.below(15) === 0 ? { engine: 'Other engine' } : {};
    observations.push({ kind: 'cited-pages', label: 'Owned pages', value, details: { ...details, ...(coverage === undefined ? {} : { coverage }), ...elsewhere } });
  }
  cited.links.forEach(({ url, details: marks }, index) => {
    observations.push({ kind: 'citation', label: random.below(3) ? 'Page ' + index : ' ', value: 'Reference', url, details: { ...details, ...marks } });
  });
  if (base.providerId === 'serpapi' && random.below(5) === 0) {
    observations.push({ kind: 'collection-receipt', label: 'Supplier requests', value: 2,
      details: { receipts: [{ searchId: 'initial' }, { searchId: 'ledger-' + random.below(50) }] } });
  }
  const input = { prompt: question, ...(details.method === 'import' ? { answer: 'Saved ' + random.below(30) } : {}) };
  return { ...base, capability: 'answers', input, observations };
}

function rankFinding(random, aim) {
  const details = {};
  const stateOf = { found: 'found', outside: 'not in returned results', empty: 'empty result list', partial: 'partial result list', unknown: 'unknown state' };
  if (aim === 'ranked') return { value: 1 + random.below(100), details };
  if (aim !== 'any') {
    details.state = stateOf[aim];
    details.returned = random.pick(returnedFor[details.state] ?? [0, 8, null]);
    return { value: null, details };
  }
  const roll = random.below(4);
  const value = roll === 0 ? random.pick([0, 2.5, 2147483648, '3', -4, 7]) : null;
  const state = random.pick(rankStates);
  if (random.below(8)) details.state = state;
  details.returned = random.pick(returnedFor[state] ?? [0, 8, null]);
  return { value, details };
}

function rankRun(random, base, aims) {
  const findings = 1 + random.below(3);
  const observations = [];
  for (let index = 0; index < findings; index += 1) {
    const keyword = 'tea keyword ' + String(random.below(150)).padStart(3, '0');
    const { value, details } = rankFinding(random, aims());
    if (random.below(3)) details.supplierSearchId = 'rank-search-' + random.below(300);
    if (base.providerId === 'dataforseo' && random.below(2)) details.taskId = 'task-' + random.below(200);
    if (random.below(2)) details.observedAt = writtenTime(random, base.createdAt);
    else if (base.providerId === 'dataforseo') details.datetime = writtenTime(random, base.createdAt).replace('T', ' ').replace(/\.\d+Z$/, ' +00:00');
    observations.push({ kind: 'rank', label: keyword, value, details });
  }
  return { ...base, capability: 'organic', input: { keyword: observations[0].label }, observations };
}

function readingRun(random, base, project) {
  const own = ownHosts[project.index].replace(/^www\./, '');
  const target = random.below(2) ? own : random.pick(['site-a.example', 'site-b.example', 'www.site-a.example']);
  if (random.below(2)) {
    const scale = random.pick([[0, 100], [0, 100], [0, 1000], undefined]);
    const observations = [
      { kind: 'link-metric', label: 'referring domains', value: random.below(500), details: { scope: 'backlink-index', target, metric: 'referring_domains' } },
      { kind: 'link-metric', label: 'rank', value: random.below(100), details: { scope: 'backlink-index', target, metric: 'rank', ...(scale ? { scale } : {}) } },
    ];
    return { ...base, capability: 'backlinks', input: random.below(3) ? { target } : {}, observations, completedAt: random.below(4) ? base.createdAt : null };
  }
  const observations = random.below(5) ? [{ kind: 'domain-metric', label: 'etv', value: random.below(90000) / 2, details: {} }] : [];
  return { ...base, capability: 'domain', input: random.below(3) ? { target } : {}, observations };
}

function inTurn(list) {
  let count = 0;
  return () => list[count++ % list.length];
}

function runsOf(random, projects) {
  const runs = [];
  const answerAim = inTurn(answerAims);
  const rankAim = inTurn(rankAims);
  for (let index = 0; index < runCount; index += 1) {
    const project = projects[random.below(projects.length)];
    const createdAt = at(random.below(400 * 86400));
    const status = random.below(20) === 0 ? random.pick(['failed', 'queued', 'running']) : 'completed';
    const base = { id: idFor(scope, 'run:' + index), label: 'seeded ' + index, projectId: project.id, providerId: random.pick(suppliers),
      series: random.pick(seriesPool), status, createdAt };
    const roll = random.below(10);
    if (roll < 6) runs.push(answerRun(random, base, project, answerAim()));
    else if (roll < 8) runs.push(rankRun(random, base, rankAim));
    else runs.push(readingRun(random, base, project));
  }
  return runs;
}

function counted(values) {
  const counts = {};
  for (const value of values) counts[value] = (counts[value] ?? 0) + 1;
  return counts;
}

// The proof of the set: every bucket, rank state and page owner shows at least `least` times in what the old code read.
export function coverageOf(steps) {
  const reads = (name) => steps.filter((step) => step.read === name).flatMap((step) => step.output ?? []);
  const buckets = counted(reads('questions').filter((row) => row.kept).map((row) => row.bucket));
  const states = counted(reads('ranks').map((row) => row.latestEvidence.status));
  const owners = counted(steps.filter((step) => step.read === 'cited-pages').flatMap((step) => step.output.pages).map((page) => page.owner));
  const wanted = { buckets: ['no-answer', 'unattributed', 'partial-list', 'missing-list', 'owned-cited', 'empty-list', 'competing-no-owned', 'other-sources'],
    states: ['ranked', 'found-without-position', 'outside-observed', 'empty-results', 'partial-results', 'unknown'], owners: ['project', 'competitor', 'other'] };
  const found = { buckets, states, owners };
  const short = Object.entries(wanted).flatMap(([group, names]) => names.filter((name) => (found[group][name] ?? 0) < least).map((name) => group + ' ' + name));
  if (short.length) throw new Error('The seeded set shows too few of: ' + short.join(', ') + ' ' + JSON.stringify(found));
  return found;
}

export function seededScenario(seeded) {
  return () => {
    const random = seeded(24);
    const projects = domains.map((domain, index) => ({ id: idFor(scope, 'project:' + index), index, tenant, name: 'Seeded ' + index, domain,
      market: 'US', language: 'en' }));
    const runs = runsOf(random, projects);
    const stored = projects.map(({ index: _, ...project }) => project);
    const reads = projects.flatMap((project) => [
      { read: 'answers', projectId: project.id },
      { read: 'questions', projectId: project.id },
      { read: 'ranks', name: '30 days', projectId: project.id, days: 30 },
      { read: 'ranks', name: '365 days', projectId: project.id, days: 365 },
      { read: 'dashboard', name: 'one day', tenant, projectId: project.id, days: '1' },
      { read: 'dashboard', name: '30 days', tenant, projectId: project.id, days: '30' },
      { read: 'dashboard', name: '365 days', tenant, projectId: project.id, days: '365' },
      { read: 'cohorts', tenant, projectId: project.id, query: { baselineFrom: at(240 * 86400).slice(0, 10), baselineTo: at(121 * 86400).slice(0, 10),
        currentFrom: at(120 * 86400).slice(0, 10), currentTo: at(0).slice(0, 10), limit: '200', evidenceLimit: '20' } },
      { read: 'cited-pages', tenant, projectId: project.id, days: '365', limit: '200', competitors },
      { read: 'cited-sites', projectId: project.id },
      { read: 'authority', projectId: project.id, domain: project.domain },
      { read: 'site-readings', projectId: project.id, sites: ['site-a.example', 'site-b.example', ownHosts[project.index].replace(/^www\./, '')],
        projectSite: ownHosts[project.index].replace(/^www\./, '') },
    ]);
    return { file: 'seeded-2000-runs', from: ['apps/api/src/answer-measurements.ts', 'apps/api/src/citation-dataset.ts', 'apps/api/src/organic-ranks.ts',
      'apps/api/src/site-authority.ts', 'apps/api/src/destination-metrics.ts', 'apps/api/src/cited-sites.ts', 'apps/api/src/dashboard.service.ts',
      'apps/api/src/answer-cohorts.service.ts', 'apps/api/src/buyer-questions.service.ts'],
    name: '2,000 seeded runs over 13 suppliers and four projects', check: coverageOf,
    steps: [{ projects: stored }, { runs }, ...reads] };
  };
}
