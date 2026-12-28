// SPDX-License-Identifier: Apache-2.0
// The runs of the old figure tests, made again with the same values and a standing clock, read through the old code. Each
// scenario is named after the old test it carries; its reads are those the old test asserted on, plus the steps behind them.
import { idFor } from './figures.mjs';

const moment = '2026-06-15T12:00:00.000Z';
const dayMs = 86400000;
const ago = (days) => new Date(Date.parse(moment) - days * dayMs).toISOString();
const label = (days) => ago(days).slice(0, 10);
const tenant = 'g24';

function projectOf(scope, name, values = {}) {
  return { id: idFor(scope, 'project:' + name), tenant, name, domain: 'example.org', market: 'US', language: 'en', ...values };
}

// answer-measurements.test.mjs: "coverage, citations, cohorts and reports count original answer receipts at the source date"
function measurements() {
  const scope = 'old:answer-measurements';
  const project = projectOf(scope, 'Original answer dates');
  let count = 0;
  const save = ({ runAge, captured, receipt, legacy, missing, noAnswer, method = 'search-surface', host = 'answer.example' }) => {
    count += 1;
    const id = idFor(scope, 'run:' + count);
    const details = { engine: 'Measured engine', model: 'Observed model', prompt: 'Who is cited?', method, market: 'US', language: 'en',
      ...(captured ? { observedAt: captured } : {}), ...(receipt && !legacy ? { supplierSearchId: receipt } : {}) };
    const observations = noAnswer ? [{ kind: 'answer-availability', label: details.prompt, value: null,
      details: { ...details, status: 'no answer returned' } }] : [
      { kind: 'answer', label: details.prompt, value: 'A captured answer.', details },
      { kind: 'mention', label: 'Project', value: 0, details },
      { kind: 'cited-pages', label: 'Owned pages', value: 0, details: { ...details, coverage: missing ? 'partial' : 'supplied' } },
      { kind: 'citation', label: 'Recorded page', url: 'https://' + host + '/page', value: 'Reference', details },
    ];
    if (legacy) observations.push({ kind: 'collection-receipt', label: 'Supplier requests', value: 2,
      details: { receipts: [{ searchId: 'shared-initial-search' }, { searchId: receipt }] } });
    return { id, label: 'run ' + count, projectId: project.id, createdAt: ago(runAge), series: '1'.repeat(64), providerId: 'serpapi',
      capability: 'answers', input: { prompt: details.prompt }, status: 'completed', observations };
  };
  const captured = ago(3);
  const runs = [
    save({ runAge: 3, captured, receipt: 'final-one', legacy: true }),
    save({ runAge: 1, captured, receipt: 'final-one' }),
    save({ runAge: 2, receipt: 'final-two', legacy: true, missing: true }),
    save({ runAge: 1, receipt: 'independent', noAnswer: true }),
    save({ runAge: 0, receipt: 'independent', noAnswer: true }),
    save({ runAge: 35, method: 'import', host: 'old.example' }),
    save({ runAge: 1, method: 'import', host: 'old.example' }),
    save({ runAge: 1, captured: ago(40), receipt: 'old', host: 'old.example' }),
    { id: idFor(scope, 'run:blank'), label: 'blank answer', projectId: project.id, createdAt: ago(2), series: '1'.repeat(64),
      providerId: 'serpapi', capability: 'answers', input: {}, status: 'completed',
      observations: [{ kind: 'answer', label: 'Empty extension response', value: ' ', details: { engine: 'Measured engine' } }] },
  ];
  const windows = { baselineFrom: label(14), baselineTo: label(8), currentFrom: label(7), currentTo: label(0) };
  const projectId = project.id;
  return {
    file: 'old-answer-measurements', from: ['apps/api/test/answer-measurements.test.mjs', 'apps/api/src/answer-measurements.ts'],
    name: 'coverage, citations, cohorts and reports count original answer receipts at the source date',
    steps: [
      { projects: [project] }, { runs },
      { read: 'dashboard', tenant, projectId, days: '7' },
      { read: 'cohorts', tenant, projectId, query: windows },
      { read: 'answers', projectId },
      { read: 'questions', projectId },
    ],
  };
}

// answer-cohorts.test.mjs: "UTC answer cohorts preserve evidence, denominator and selector identity across both periods"
function cohorts() {
  const scope = 'old:answer-cohorts';
  const base = { name: 'Answer test', domain: 'example.org', market: 'US', language: 'en' };
  const project = projectOf(scope, 'project', base);
  const sibling = projectOf(scope, 'sibling', base);
  const foreign = projectOf(scope, 'foreign', { ...base, tenant: 'g24-other' });
  const windows = { baselineFrom: '2024-02-01', baselineTo: '2024-02-29', currentFrom: '2024-03-01', currentTo: '2024-03-31' };
  const selectors = { engine: 'Recorded engine', method: 'model-api', model: 'actual-model-v1', market: 'US', language: 'en', prompt: 'Which sources?' };
  let count = 0;
  const record = (name, { day = '2024-02-29T20:00:00Z', at = day, context = {}, series = 'a'.repeat(64), projectId = project.id,
    mentioned = 1, cited = 0, noAnswer = false, input, status = 'completed', prefixMetadata = false, secondAnswer = false,
    providerId = 'recorded' } = {}) => {
    count += 1;
    const details = { ...selectors, ...context, ...(at ? { observedAt: at } : {}) };
    const id = idFor(scope, 'run:' + count);
    const observations = noAnswer
      ? [{ kind: 'answer-availability', label: details.prompt, value: null, details: { ...details, status: 'no answer returned' } }]
      : [{ kind: 'answer', label: 'Observed answer', value: 'A recorded response.', details },
        { kind: 'mention', label: 'Example', value: mentioned, details },
        { kind: 'cited-pages', label: 'Distinct project URLs cited', value: cited,
          details: { ...details, coverage: cited === null ? 'not supplied' : 'supplied' } }];
    if (prefixMetadata) observations.unshift({ kind: 'source', label: 'Supplier', value: 'Captured' });
    if (secondAnswer) observations.push({ kind: 'answer', label: 'Another answer', value: 'Different text.', details });
    return { id, label: name, projectId, providerId, capability: 'answers', status, series,
      input: input ?? { prompt: details.prompt ?? '', capture: id }, observations: JSON.parse(JSON.stringify(observations)), createdAt: new Date(day).toISOString() };
  };
  const current = '2024-03-01T00:00:00Z';
  const query = (overrides = {}) => ({ ...windows, ...overrides });
  const read = (name, projectId, overrides) => ({ read: 'cohorts', name, tenant, projectId, query: query(overrides) });
  const first = [
    record('first: run in May, captured in the baseline', { day: '2024-05-01T00:00:00Z', at: '2024-03-01T00:30:00+01:00' }),
    record('second: not mentioned, cited twice', { day: current, mentioned: 0, cited: 2 }),
    record('third: mention and citation unknown', { day: current, mentioned: null, cited: null }),
    record('no answer returned', { day: current, noAnswer: true }),
    record('the right end is exclusive at UTC midnight', { day: '2024-04-01T00:00:00Z' }),
    record('a failed run', { day: current, status: 'failed' }),
    record('another project of the same workspace', { day: current, projectId: sibling.id }),
    record('a project of another workspace', { day: current, projectId: foreign.id }),
  ];
  const differing = Object.entries({ engine: 'Alternate', method: 'search-surface', model: 'actual-model-v2', market: 'GB',
    language: 'fr', prompt: 'Which sources? Extra question' }).map(([field, value]) => record('another ' + field, { day: current, context: { [field]: value } }));
  const noModels = [undefined, 'unknown'].flatMap((noModel) => [
    record('model ' + (noModel ?? 'missing') + ' in the baseline', { context: { model: noModel }, day: '2024-02-14T00:00:00Z' }),
    record('model ' + (noModel ?? 'missing') + ' in the current period', { context: { model: noModel }, day: current }),
  ]);
  const replay = { context: { method: 'import' }, at: null, input: { prompt: selectors.prompt, answer: 'Unchanged capture' } };
  const old = { ...replay, input: { prompt: selectors.prompt, answer: 'Older capture' } };
  const second = [
    ...differing, ...noModels,
    record('another series', { day: current, series: 'b'.repeat(64) }),
    record('an import, first', replay),
    record('the same import again, later, with a finding before it', { ...replay, day: current, prefixMetadata: true }),
    record('an older import, before both periods', { ...old, day: '2023-01-01T00:00:00Z' }),
    record('the older import again, in the current period', { ...old, day: current }),
  ];
  const sparse = { series: 'd'.repeat(64), mentioned: null, cited: null };
  const third = [record('sparse, baseline', sparse), record('sparse, current', { ...sparse, day: current })];
  const fourth = [record('two answers in one run', { series: 'e'.repeat(64), day: current, secondAnswer: true })];
  const suppliers = [];
  for (const providerId of ['dataforseo', 'brave-answers', 'grok-search']) {
    for (const when of ['2024-02-05T00:00:00Z', current]) {
      suppliers.push(record(providerId + ' copied model ' + when, { projectId: sibling.id, providerId, day: when, context: { model: 'requested' },
        input: { prompt: selectors.prompt, model: 'requested' } }));
      suppliers.push(record(providerId + ' model from the supplier ' + when, { projectId: sibling.id, providerId, day: when,
        context: { model: 'requested', modelSource: 'provider' }, input: { prompt: selectors.prompt, model: 'requested' } }));
    }
  }
  suppliers.push(record('dataforseo date with a space, another model than asked', { projectId: sibling.id, providerId: 'dataforseo', day: current,
    at: '2024-03-01 00:30:00 +01:00', context: { model: 'explicit-version' }, input: { prompt: selectors.prompt, model: 'requested' } }));
  for (const providerId of ['exa-answer', 'you-research']) {
    suppliers.push(record(providerId + ' copied market and language', { projectId: sibling.id, providerId }));
    suppliers.push(record(providerId + ' market and language not reported', { projectId: sibling.id, providerId, day: current,
      context: { market: null, language: null, marketSource: 'not reported', languageSource: 'not reported',
        projectMarket: 'US', projectLanguage: 'en' } }));
  }
  const refusals = [{ currentFrom: '2024-02-29' }, { baselineFrom: '2023-02-29' }, { baselineTo: '2024-01-15' },
    { baselineFrom: '2022-01-01' }, { currentTo: '2024-02-30' }, { limit: '0' }, { evidenceLimit: '21' },
    { evidenceOffset: '-1' }, { baselineTo: '' }].map((overrides) => read('refused: ' + JSON.stringify(overrides), project.id, overrides));
  return {
    file: 'old-answer-cohorts', from: ['apps/api/test/answer-cohorts.test.mjs', 'apps/api/src/answer-cohorts.service.ts'],
    name: 'UTC answer cohorts preserve evidence, denominator and selector identity across both periods',
    steps: [
      { projects: [project, sibling, foreign] },
      read('no rows', project.id),
      { runs: first }, read('first runs', project.id),
      { runs: second }, read('all groups', project.id),
      read('second group page', project.id, { limit: '1', offset: '1' }),
      read('evidence 2 from offset 1', project.id, { evidenceLimit: '2', evidenceOffset: '1' }),
      { runs: third }, read('sparse series', project.id),
      { runs: fourth }, read('two answers in one run', project.id),
      { runs: suppliers }, read('older collectors', sibling.id),
      read('a project of another workspace', foreign.id),
      ...refusals,
      { read: 'answers', projectId: project.id }, { read: 'answers', projectId: sibling.id },
    ],
  };
}

// rank-dashboard.test.mjs: "organic dashboard dates original receipts, keeps distinct live samples and addresses the first stored evidence"
function ranks() {
  const scope = 'old:rank-dashboard';
  const project = projectOf(scope, 'Stored rank evidence');
  const stamp = ago(2);
  let count = 0;
  const save = (day, keyword, details, value = 4, status = 'completed', providerId = 'serpapi') => {
    count += 1;
    return { id: idFor(scope, 'run:' + count), label: keyword + ' ' + count, projectId: project.id, series: 'c'.repeat(64), createdAt: ago(day),
      providerId, capability: 'rank', status, input: { keyword },
      observations: [{ kind: 'supplier', label: 'Source', value: 'Archived' }, { kind: 'rank', label: keyword, value, details }] };
  };
  const legacyDate = stamp.replace('T', ' ').replace('Z', ' +00:00');
  const runs = [
    save(3, 'guide', { supplierSearchId: 'first', observedAt: ago(3) }, 2),
    save(2, 'guide', { supplierSearchId: 'new', observedAt: stamp, state: 'not in returned results', returned: 8 }, null),
    save(1, 'guide', { supplierSearchId: 'new', observedAt: stamp, state: 'not in returned results', returned: 8 }, null),
    save(0, 'guide', { supplierSearchId: 'first', observedAt: ago(3) }, 2),
    save(0, 'guide', {}, 1, 'failed'),
    save(40, 'old cached', { supplierSearchId: 'older' }),
    save(1, 'old cached', { supplierSearchId: 'older' }),
    save(1, 'old source timestamp', { observedAt: ago(40) }),
    // The old test dates this two days after its own clock; here it lies after the year 2090, see database.mjs.
    save(1, 'future source timestamp', { observedAt: '2099-01-01T00:00:00.000Z' }),
    save(2, 'independent', {}, null),
    save(1, 'independent', {}, null),
    save(1, 'vendor date', { taskId: 'task', datetime: legacyDate }, 7, 'completed', 'dataforseo'),
    save(0, 'vendor date', { taskId: 'task', datetime: legacyDate }, 7, 'completed', 'dataforseo'),
    save(1, 'invalid date', { observedAt: '2025-02-30T24:69:00Z' }, -2),
    save(1, 'fraction', { state: 'found' }, 2.5),
    save(1, 'oversized', { state: 'found' }, 2147483648),
  ];
  return {
    file: 'old-rank-dashboard', from: ['apps/api/test/rank-dashboard.test.mjs', 'apps/api/src/organic-ranks.ts'],
    name: 'organic dashboard dates original receipts, keeps distinct live samples and addresses the first stored evidence',
    steps: [{ projects: [project] }, { runs }, { read: 'dashboard', tenant, projectId: project.id, days: '7' },
      { read: 'ranks', projectId: project.id, days: 7 }],
  };
}

// site-authority.test.mjs: "the dashboard reports the authority of the project site from its backlink measurements"
function authority() {
  const scope = 'old:site-authority';
  const project = projectOf(scope, 'Authority', { domain: 'https://www.example.org' });
  const metric = (target, name, value, scale) => {
    const details = { scope: 'backlink-index', taskId: 'task', target, metric: name, unit: 'domains' };
    if (scale) details.scale = scale;
    return { kind: 'link-metric', label: name.replaceAll('_', ' '), value, details };
  };
  const save = (name, day, observations) => ({ id: idFor(scope, 'run:' + name), label: name, projectId: project.id, series: 'a'.repeat(64),
    createdAt: ago(day), completedAt: ago(day), providerId: 'dataforseo', capability: 'backlinks', status: 'completed', input: {}, observations });
  const oldest = save('oldest', 90, [metric('example.org', 'referring_domains', 40)]);
  const earlier = save('earlier', 60, [metric('example.org', 'referring_domains', 50), metric('example.org', 'rank', 210, [0, 1000])]);
  const latest = save('latest', 10, [metric('example.org', 'referring_domains', 65), metric('example.org', 'rank', 240, [0, 1000])]);
  const competitor = save('competitor', 1, [metric('competitor.example', 'referring_domains', 900), metric('competitor.example', 'rank', 700, [0, 1000])]);
  const read = { read: 'authority', projectId: project.id, domain: project.domain };
  return {
    file: 'old-site-authority', from: ['apps/api/test/site-authority.test.mjs', 'apps/api/src/site-authority.ts'],
    name: 'the dashboard reports the authority of the project site from its backlink measurements',
    steps: [{ projects: [project] }, read, { runs: [oldest, earlier, latest, competitor] }, read,
      { read: 'dashboard', tenant, projectId: project.id }, { remove: [latest.id] }, read],
  };
}

// destination-metrics.test.mjs and destination-citations.test.mjs of 029: the two reads that live in the research core.
function destinations() {
  const scope = 'old:destination-metrics';
  const project = projectOf(scope, 'Measured destinations');
  const other = projectOf(scope, 'Another project');
  const referring = (value) => ({ kind: 'link-metric', label: 'referring domains', value, details: { metric: 'referring_domains' } });
  const visits = (value) => ({ kind: 'domain-metric', label: 'etv', value, details: { unit: 'estimated-visits-per-month' } });
  const measure = (name, { projectId = project.id, age, capability, target, observations, status = 'completed' }) => ({
    id: idFor(scope, 'run:' + name), label: name, projectId, createdAt: ago(age), series: '3'.repeat(64), providerId: 'dataforseo', capability,
    input: target === undefined ? {} : { target }, status, observations });
  const runs = [
    measure('older backlinks', { age: 20, capability: 'backlinks', target: 'measured.example.com', observations: [referring(80)] }),
    measure('newest backlinks with www', { age: 2, capability: 'backlinks', target: 'www.measured.example.com', observations: [referring(120)] }),
    measure('a failed run', { age: 1, capability: 'backlinks', target: 'measured.example.com', observations: [referring(999)], status: 'failed' }),
    measure('another project', { projectId: other.id, age: 0, capability: 'backlinks', target: 'measured.example.com', observations: [referring(5)] }),
    measure('reach with a path', { age: 3, capability: 'domain', target: 'https://measured.example.com/tools',
      observations: [{ kind: 'domain-metric', label: 'count', value: 40 }, visits(3400.5)] }),
    measure('reach without a target', { age: 1, capability: 'domain', target: undefined, observations: [visits(10)] }),
  ];
  const later = [
    measure('reach site backlinks', { age: 1, capability: 'backlinks', target: 'reach.example.com', observations: [referring(50)] }),
    measure('reach site visits', { age: 1, capability: 'domain', target: 'reach.example.com', observations: [visits(90000)] }),
  ];
  const sites = ['measured.example.com', 'unmeasured.example.com', 'reach.example.com'];
  const citedScope = 'old:destination-citations';
  const cited = projectOf(citedScope, 'Cited destinations');
  const answer = (age, receipt, urls) => {
    const details = { engine: 'Measured engine', model: 'Observed model', prompt: 'Which research tools are good?', method: 'search-surface',
      market: 'US', language: 'en', observedAt: ago(age), supplierSearchId: receipt };
    const observations = [{ kind: 'answer', label: details.prompt, value: 'A captured answer.', details },
      ...urls.map((url) => ({ kind: 'citation', label: 'Recorded page', url, value: 'Reference', details }))];
    return { id: idFor(citedScope, 'run:' + receipt), label: receipt, projectId: cited.id, createdAt: ago(age), series: '2'.repeat(64),
      providerId: 'serpapi', capability: 'answers', input: { prompt: details.prompt }, status: 'completed', observations };
  };
  const answers = [
    answer(1, 'first', ['https://www.cited.example.com/tools/research-desk', 'https://github.com/example-org/awesome-research']),
    answer(2, 'second', ['https://cited.example.com/best-research-tools']),
    answer(3, 'third', ['https://CITED.example.com/compare']),
    answer(120, 'too-old', ['https://cited.example.com/archive']),
    answer(4, 'fourth', ['https://reviews.example.net/a', 'https://www.reviews.example.net/b', 'https://blog.example.net/c', 'https://docs.example.org/d']),
  ];
  return {
    file: 'old-destination-readings',
    from: ['apps/api/test/destination-metrics.test.mjs', 'apps/api/test/destination-citations.test.mjs', 'apps/api/src/destination-metrics.ts',
      'apps/api/src/cited-sites.ts'],
    name: 'a destination shows the newest authority and reach readings of its own site; a destination the project\'s AI answers cite ranks higher',
    steps: [
      { projects: [project, other, cited] },
      { read: 'site-readings', name: 'before any run', projectId: project.id, sites },
      { runs },
      { read: 'site-readings', name: 'newest readings', projectId: project.id, sites },
      { read: 'site-readings', name: 'a reading as it stood on a day leaves out later runs', projectId: project.id, sites, until: ago(10) },
      { read: 'site-readings', name: 'a run without a target belongs to no destination', projectId: project.id, sites: ['example.org'] },
      { read: 'site-readings', name: 'a run without a target measured the project site', projectId: project.id, sites: ['example.org'], projectSite: 'example.org' },
      { runs: later },
      { read: 'site-readings', name: 'after the reach site was measured', projectId: project.id, sites },
      { runs: answers },
      { read: 'cited-sites', name: 'cited sites of the last 90 days', projectId: cited.id },
    ],
  };
}

export const oldTestScenarios = [measurements, cohorts, ranks, authority, destinations];
export { moment as oldTestMoment };
