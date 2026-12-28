// SPDX-License-Identifier: Apache-2.0
// T904: the rank comparison of the old worker. `rank-position.json` runs its rule for one run (`position`,
// `apps/api/src/alert-worker.ts:18-41`) on made-up observations. `rank-pairs.json` stores made-up runs in a database of
// this lane, lets the old trigger queue the checks and the old worker evaluate them (`alert-worker.ts:86-159`), and keeps
// the alerts it wrote. The observations of the five runs of the old test are made by the old supplier helpers.
import { caseFile } from './messages.mjs';

const ctx = { domain: 'example.org', market: 'US', language: 'en' };

function rankObservation(change = {}) {
  const details = { market: 'US', country: 'us', language: 'en', device: 'desktop', supplierSearchId: 'search-a',
    observedAt: '2026-08-01T12:00:00Z', returned: 10, suppliedRows: 10, state: 'found', ...change.details };
  for (const [key, value] of Object.entries(details)) {
    if (value === undefined) delete details[key];
  }
  const observation = { kind: 'rank', label: 'golden keyword', value: 3, url: 'https://example.org/', details, ...change };
  if (change.details === null) observation.details = null;
  else observation.details = details;
  return observation;
}

const other = { kind: 'organic-result', label: 'Example', value: 1, url: 'https://example.org/', details: {} };

const positionCases = [
  ['no observation', []],
  ['one rank observation', [rankObservation()]],
  ['one rank observation among organic results', [rankObservation(), other, { ...other, value: 2 }]],
  ['two rank observations', [rankObservation(), rankObservation({ value: 4 })]],
  ['a kind written in capitals', [rankObservation({ kind: 'Rank' })]],
  ['value 1', [rankObservation({ value: 1 })]],
  ['value 2147483647', [rankObservation({ value: 2147483647 })]],
  ['value 2147483648', [rankObservation({ value: 2147483648 })]],
  ['value 0', [rankObservation({ value: 0 })]],
  ['value -1', [rankObservation({ value: -1 })]],
  ['value 2.5', [rankObservation({ value: 2.5 })]],
  ['value 1e3', [rankObservation({ value: 1e3 })]],
  ['value as text', [rankObservation({ value: '3' })]],
  ['value null', [rankObservation({ value: null })]],
  ['value missing', [rankObservation({ value: undefined })]],
  ['details null', [rankObservation({ details: null })]],
  ['details missing', [{ kind: 'rank', value: 3 }]],
  ['market empty', [rankObservation({ details: { market: '' } })]],
  ['market of spaces', [rankObservation({ details: { market: '  ' } })]],
  ['market of a tab', [rankObservation({ details: { market: '\t' } })]],
  ['market missing', [rankObservation({ details: { market: undefined } })]],
  ['market as a number', [rankObservation({ details: { market: 840 } })]],
  ['market with spaces around is kept as it is', [rankObservation({ details: { market: ' US ' } })]],
  ['market that is not Latin', [rankObservation({ details: { market: 'Ελλάδα' } })]],
  ['language empty', [rankObservation({ details: { language: '' } })]],
  ['language missing', [rankObservation({ details: { language: undefined } })]],
  ['device of spaces', [rankObservation({ details: { device: ' ' } })]],
  ['device missing', [rankObservation({ details: { device: undefined } })]],
  ['country missing', [rankObservation({ details: { country: undefined } })]],
  ['country null', [rankObservation({ details: { country: null } })]],
  ['country empty', [rankObservation({ details: { country: '' } })]],
  ['country as a number', [rankObservation({ details: { country: 840 } })]],
  ['time missing', [rankObservation({ details: { observedAt: undefined } })]],
  ['time as a number', [rankObservation({ details: { observedAt: 1785585600000 } })]],
  ['time with Z', [rankObservation({ details: { observedAt: '2026-08-01T12:00:00Z' } })]],
  ['time with milliseconds', [rankObservation({ details: { observedAt: '2026-08-01T12:00:00.123Z' } })]],
  ['time with nine digits of fraction', [rankObservation({ details: { observedAt: '2026-08-01T12:00:00.123456789Z' } })]],
  ['time with a positive offset', [rankObservation({ details: { observedAt: '2026-08-02T01:30:00+02:00' } })]],
  ['time with a negative offset', [rankObservation({ details: { observedAt: '2026-08-01T07:00:00-05:30' } })]],
  ['time without a zone', [rankObservation({ details: { observedAt: '2026-08-01T12:00:00' } })]],
  ['time with a small z', [rankObservation({ details: { observedAt: '2026-08-01T12:00:00z' } })]],
  ['time with a space for T', [rankObservation({ details: { observedAt: '2026-08-01 12:00:00Z' } })]],
  ['time without seconds', [rankObservation({ details: { observedAt: '2026-08-01T12:00Z' } })]],
  ['time as a date only', [rankObservation({ details: { observedAt: '2026-08-01' } })]],
  ['time with a space before it', [rankObservation({ details: { observedAt: ' 2026-08-01T12:00:00Z' } })]],
  ['time on 30 February', [rankObservation({ details: { observedAt: '2026-02-30T12:00:00Z' } })]],
  ['time in month 13', [rankObservation({ details: { observedAt: '2026-13-01T12:00:00Z' } })]],
  ['time at 24:00', [rankObservation({ details: { observedAt: '2026-08-01T24:00:00Z' } })]],
  ['time with an offset of 99:99', [rankObservation({ details: { observedAt: '2026-08-01T12:00:00+99:99' } })]],
  ['time in year 0000', [rankObservation({ details: { observedAt: '0000-01-01T00:00:00Z' } })]],
  ['supplier id missing', [rankObservation({ details: { supplierSearchId: undefined } })]],
  ['supplier id empty', [rankObservation({ details: { supplierSearchId: '' } })]],
  ['supplier id as a number', [rankObservation({ details: { supplierSearchId: 42 } })]],
];

// Numbers as the supplier may have written them: the old code reads the stored JSON text, so only the value counts.
const writtenValue = (text) => JSON.stringify([rankObservation({ value: 999 })]).replace('"value":999', '"value":' + text);
const writtenCases = [
  ['value written 3.0', writtenValue('3.0')],
  ['value written 1e3', writtenValue('1e3')],
  ['value written 2.50', writtenValue('2.50')],
  ['value written -0', writtenValue('-0')],
  ['value written 2147483647.0', writtenValue('2147483647.0')],
  ['value written 2.147483648e9', writtenValue('2.147483648e9')],
];

async function positionFile(tools) {
  const { position } = await tools.old('apps/api/dist/alert-worker.js', ['position']);
  const texts = [...positionCases.map(([name, observations]) => [name, JSON.stringify(observations)]), ...writtenCases];
  const lines = texts.map(([name, text]) => {
    const found = position(JSON.parse(text));
    let output = null;
    if (found) output = { ...found, date: found.date.toISOString(), supplierSearchId: found.supplierSearchId ?? null };
    return { name, input: [text], output };
  });
  tools.file('rank-position.json', caseFile(['apps/api/src/alert-worker.ts'], [
    'The position the old worker reads from the observations of one run, or null when the run has none. `input` is the stored',
    'JSON text of the observations, which the old code parses first. `date` is the time as JavaScript read it, to the',
    'millisecond; `context` is compared as a whole between two runs, so only its equality matters. A missing supplier id is',
    'written as null; the old code treats both alike.',
  ], lines));
  return lines.length;
}

// Five runs of one series as the old test made them, each observation written by the old supplier helpers.
async function oldTestSeries(tools) {
  const helpers = await tools.old('packages/providers/dist/vendor-utils.js');
  const observed = [
    { p: 3, t: 1, id: 'a' }, { p: 7, t: 2, id: 'b' }, { p: 8, t: 3, id: 'b' }, { p: 0, t: 4, id: 'c' }, { p: 2, t: 5, id: 'd' },
  ];
  const labels = ['rank-first', 'rank-change', 'same-receipt', 'unknown-position', 'unknown-baseline'];
  return observed.map(({ p, t, id }, at) => {
    const observedAt = helpers.receiptTime({ created_at: '2026-08-0' + t + ' 12:00:00 UTC' });
    const organic = p ? [{ kind: 'organic-result', label: 'Example', value: p, url: 'https://example.org/', details: {} }] : [];
    const details = { market: 'US', country: 'us', language: 'en', device: 'desktop', supplierSearchId: id, observedAt,
      supplierRequests: 1, searchSubmissions: 1, archiveReads: 0, freshness: 'cache permitted' };
    const result = helpers.ranks(ctx, 'Rank', organic, details, organic.length);
    return { label: labels[at], completedAt: '2026-08-0' + t + 'T12:00:05Z', observations: result.observations };
  });
}

const day = (number, time = '12:00:00') => '2026-08-' + String(number).padStart(2, '0') + 'T' + time + 'Z';

function pair(earlier, newer, more = {}) {
  return [
    { label: 'earlier', completedAt: day(1, '12:00:05'), observations: [rankObservation(earlier)] },
    { label: 'newer', completedAt: day(2, '12:00:05'),
      observations: [rankObservation({ value: 7, ...newer, details: { observedAt: day(2), supplierSearchId: 'search-b',
        ...newer?.details } })], ...more },
  ];
}

const withDetails = (details, value) => ({ ...(value === undefined ? {} : { value }), details });

function pairScenarios(fiveOfTheOldTest) {
  return [
    ['the five runs of the old test', { runs: fiveOfTheOldTest }],
    ['a move from 3 to 7', { runs: pair({}, {}) }],
    ['a move from 7 to 3', { runs: pair({ value: 7 }, { value: 3 }) }],
    ['the same position', { runs: pair({ value: 3 }, { value: 3 }) }],
    ['another market', { runs: pair({}, withDetails({ market: 'GB' })) }],
    ['the market in small letters', { runs: pair({}, withDetails({ market: 'us' })) }],
    ['another country', { runs: pair({}, withDetails({ country: 'gb' })) }],
    ['another language', { runs: pair({}, withDetails({ language: 'de' })) }],
    ['another device', { runs: pair({}, withDetails({ device: 'mobile' })) }],
    ['no country on the earlier side', { runs: pair(withDetails({ country: undefined }), {}) }],
    ['no country on either side', { runs: pair(withDetails({ country: undefined }), withDetails({ country: undefined })) }],
    ['country null on one side and missing on the other', { runs: pair(withDetails({ country: null }), withDetails({ country: undefined })) }],
    ['an empty country and a missing one', { runs: pair(withDetails({ country: '' }), withDetails({ country: undefined })) }],
    ['two rank observations in the newer run', { runs: [pair({}, {})[0], { ...pair({}, {})[1],
      observations: [rankObservation({ value: 7, details: { observedAt: day(2) } }), rankObservation({ value: 8, details: { observedAt: day(2) } })] }] }],
    ['two rank observations in the earlier run', { runs: [{ ...pair({}, {})[0], observations: [rankObservation(), rankObservation({ value: 4 })] },
      pair({}, {})[1]] }],
    ['a fraction', { runs: pair({}, { value: 7.5 }) }],
    ['0 in the newer run', { runs: pair({}, { value: 0 }) }],
    ['0 in the earlier run', { runs: pair({ value: 0 }, {}) }],
    ['2147483647 in the newer run', { runs: pair({ value: 1 }, { value: 2147483647 }) }],
    ['2147483648 in the newer run', { runs: pair({ value: 1 }, { value: 2147483648 }) }],
    ['a time without a zone in the newer run', { runs: pair({}, withDetails({ observedAt: '2026-08-02T12:00:00' })) }],
    ['a time without a zone in the earlier run', { runs: pair(withDetails({ observedAt: '2026-08-01T12:00:00' }), {}) }],
    ['an equal time', { runs: pair({}, withDetails({ observedAt: day(1) })) }],
    ['an earlier time in the newer run', { runs: pair({}, withDetails({ observedAt: '2026-07-31T12:00:00Z' })) }],
    ['a time later by less than a millisecond', { runs: pair(withDetails({ observedAt: '2026-08-01T12:00:00.0001Z' }),
      withDetails({ observedAt: '2026-08-01T12:00:00.0009Z' })) }],
    ['a time later by one millisecond', { runs: pair(withDetails({ observedAt: '2026-08-01T12:00:00.000Z' }),
      withDetails({ observedAt: '2026-08-01T12:00:00.001Z' })) }],
    ['a later time written with an offset', { runs: pair(withDetails({ observedAt: '2026-08-01T22:00:00Z' }),
      withDetails({ observedAt: '2026-08-02T01:00:00+02:00' })) }],
    ['the same supplier id', { runs: pair({}, withDetails({ supplierSearchId: 'search-a' })) }],
    ['no supplier id on either side', { runs: pair(withDetails({ supplierSearchId: undefined }), withDetails({ supplierSearchId: undefined })) }],
    ['a supplier id on the earlier side only', { runs: pair({}, withDetails({ supplierSearchId: undefined })) }],
    ['an empty supplier id on both sides', { runs: pair(withDetails({ supplierSearchId: '' }), withDetails({ supplierSearchId: '' })) }],
    ['an earlier run without a position, an older one with one behind it', { runs: [
      { label: 'oldest', completedAt: day(1, '06:00:00'), observations: [rankObservation({ details: { observedAt: day(1, '06:00:00') } })] },
      { label: 'earlier', completedAt: day(1, '12:00:05'), observations: [rankObservation({ value: null })] },
      pair({}, {})[1]] }],
    ['an earlier failed run is passed over', { runs: [pair({}, {})[0],
      { label: 'failed between', status: 'failed', completedAt: day(1, '18:00:00'), observations: [rankObservation({ value: 9 })] },
      pair({}, {})[1]] }],
    ['an earlier run of another capability counts', { runs: [{ ...pair({}, {})[0], capability: 'rank-watch' }, pair({}, {})[1]] }],
    ['an earlier run of another series does not count', { runs: [{ ...pair({}, {})[0], series: 'another-series' }, pair({}, {})[1]] }],
    ['an earlier run that ended at the same moment does not count', { runs: [{ ...pair({}, {})[0], completedAt: day(2, '12:00:05') },
      pair({}, {})[1]] }],
    ['two earlier runs that ended at the same moment: the larger id wins', { runs: [
      { label: 'earlier a', id: 'f0000000-0000-4000-8000-00000000000a', completedAt: day(1, '12:00:05'), observations: [rankObservation({ value: 4 })] },
      { label: 'earlier b', id: 'f0000000-0000-4000-8000-00000000000b', completedAt: day(1, '12:00:05'), observations: [rankObservation({ value: 5, details: { supplierSearchId: 'search-c' } })] },
      pair({}, {})[1]] }],
    ['a newer run of another capability is never checked', { runs: [pair({}, {})[0], { ...pair({}, {})[1], capability: 'rank-watch' }] }],
    ['a newer run without an end time is never checked', { runs: [pair({}, {})[0], { ...pair({}, {})[1], completedAt: null }] }],
    ['a newer run that failed', { runs: [pair({}, {})[0], { ...pair({}, {})[1], status: 'failed' }] }],
    ['a run that ends while running, as the old worker writes it', { runs: [pair({}, {})[0], { ...pair({}, {})[1], via: 'running' }] }],
    ['a run whose state goes back and forth is checked once', { runs: [pair({}, {})[0], { ...pair({}, {})[1], flip: true },
      { label: 'later', completedAt: day(3, '12:00:05'), observations: [rankObservation({ value: 3, details: { observedAt: day(3), supplierSearchId: 'search-c' } })] }] }],
    ['a rule made after the runs gets nothing', { ruleAfter: true, runs: pair({}, {}) }],
    ['a rule paused before the check gets nothing', { pauseBeforeCheck: true, runs: pair({}, {}) }],
    ['a paused rule queues nothing', { paused: true, runs: pair({}, {}) }],
    ['the earlier run of another project does not count', { otherProjectEarlier: true, runs: pair({}, {}) }],
    ['the newer position written 7.0', { runs: written('7.0') }],
    ['the newer position written 1e1', { runs: written('1e1') }],
    ['the newer position written 7.5e0', { runs: written('7.5e0') }],
    ['the newer position written -0', { runs: written('-0') }],
    ['a failed run gives an alert to a rule for failed runs', { trigger: 'run-failed', runs: [failedRun()] }],
    ['a completed run gives no alert to a rule for failed runs', { trigger: 'run-failed', runs: [failedRun({ status: 'completed' })] }],
    ['a paused rule for failed runs queues nothing', { trigger: 'run-failed', paused: true, runs: [failedRun()] }],
    ['a failed run of another capability gives an alert', { trigger: 'run-failed', runs: [failedRun({ capability: 'listing-check' })] }],
    ['a failed run without an end time gives no alert', { trigger: 'run-failed', runs: [failedRun({ completedAt: null })] }],
    ['a run that fails after running gives an alert', { trigger: 'run-failed', runs: [failedRun({ via: 'running' })] }],
  ];
}

// A run of the series that failed, with nothing observed.
function failedRun(change = {}) {
  return { label: 'failed', status: 'failed', completedAt: day(1, '12:00:05'), observations: [], ...change };
}

// A pair whose newer run was stored with its position written as `text`.
function written(text) {
  const [earlier, newer] = pair({}, {});
  const observationsText = JSON.stringify(newer.observations).replace('"value":7', '"value":' + text);
  return [earlier, { ...newer, observations: undefined, observationsText }];
}

// The cases that exist to show an alert. A case among them that shows none means the made-up runs do not fit together.
const showsAnAlert = new Set(['the five runs of the old test', 'a move from 3 to 7', 'a move from 7 to 3',
  'no country on either side', 'country null on one side and missing on the other', '2147483647 in the newer run',
  'a time later by one millisecond', 'a later time written with an offset', 'no supplier id on either side',
  'a supplier id on the earlier side only', 'an empty supplier id on both sides', 'an earlier failed run is passed over',
  'an earlier run of another capability counts', 'two earlier runs that ended at the same moment: the larger id wins',
  'a run that ends while running, as the old worker writes it', 'a run whose state goes back and forth is checked once',
  'the newer position written 7.0', 'the newer position written 1e1', 'a failed run gives an alert to a rule for failed runs',
  'a failed run of another capability gives an alert', 'a run that fails after running gives an alert']);

const series = 'rank:golden';

function runRow(projectId, run, index) {
  const id = run.id ?? 'e0000000-0000-4000-8000-' + String(index + 1).padStart(12, '0');
  return { id, projectId, providerId: 'rank-evidence', capability: run.capability ?? 'rank', input: { keyword: 'golden keyword' },
    series: run.series ?? series, status: run.status ?? 'completed', observations: run.observations,
    completedAt: run.completedAt === null ? null : new Date(run.completedAt) };
}

async function storeRun(database, row, run) {
  const { db, schema, drizzle } = database;
  if (run.observationsText) row.observations = drizzle.sql`${run.observationsText}::jsonb`;
  if (run.via === 'running' || run.flip) {
    await db.insert(schema.runs).values({ ...row, status: 'running', completedAt: null });
    await db.update(schema.runs).set({ status: row.status, completedAt: row.completedAt }).where(drizzle.eq(schema.runs.id, row.id));
  } else {
    await db.insert(schema.runs).values(row);
  }
  if (run.flip) {
    for (const status of ['failed', 'completed']) {
      await db.update(schema.runs).set({ status }).where(drizzle.eq(schema.runs.id, row.id));
    }
  }
}

function howStored(run) {
  if (run.via === 'running') return 'queued, then completed';
  if (run.flip) return 'completed, failed, completed again';
  return 'stored ended';
}

// A run as the case file shows it: what was stored, without the ids the database made.
function runInput(scenario, run, at) {
  const row = runRow('', run, 0);
  return { label: run.label, id: run.id, ofAnotherProject: Boolean(scenario.otherProjectEarlier && at === 0),
    capability: row.capability, series: row.series, status: row.status, completedAt: run.completedAt, how: howStored(run),
    observations: run.observations, observationsText: run.observationsText };
}

async function evaluateAll(worker) {
  for (let turns = 0; turns < 100; turns += 1) {
    if (!(await worker.evaluate())) return;
  }
  throw new Error('The old worker kept evaluating.');
}

async function scenarioOutcome(database, worker, index, [name, scenario]) {
  const { db, schema, drizzle } = database;
  await database.setMoment('2026-07-01T00:00:00Z');
  await database.tick(index * 1000);
  const projectId = 'd0000000-0000-4000-8000-' + String(index + 1).padStart(12, '0');
  const peerId = 'd1000000-0000-4000-8000-' + String(index + 1).padStart(12, '0');
  await db.insert(schema.projects).values([projectId, peerId].map((id) => ({ id, tenant: 'g26', name: 'Golden ' + index,
    domain: 'example.org', market: 'US', language: 'en' })));
  const trigger = scenario.trigger ?? 'rank-changed';
  const ruleValues = { projectId, trigger, sinkId: 'inbox', enabled: !scenario.paused };
  const makeRule = async () => (await db.insert(schema.alertRules).values(ruleValues).returning())[0];
  let rule = scenario.ruleAfter ? undefined : await makeRule();
  const labels = new Map();
  const rows = scenario.runs.map((run, at) => runRow(projectId, run, index * 100 + at));
  for (const [at, run] of scenario.runs.entries()) {
    const row = rows[at];
    if (scenario.otherProjectEarlier && at === 0) row.projectId = peerId;
    labels.set(row.id, run.label);
    await storeRun(database, row, run);
  }
  if (scenario.ruleAfter) rule = await makeRule();
  if (scenario.pauseBeforeCheck) await db.update(schema.alertRules).set({ enabled: false }).where(drizzle.eq(schema.alertRules.id, rule.id));
  await database.tick(60_000);
  const jobs = await db.select().from(schema.alertJobs).where(drizzle.eq(schema.alertJobs.ruleId, rule.id));
  await evaluateAll(worker);
  const alerts = await db.select().from(schema.researchAlerts).where(drizzle.eq(schema.researchAlerts.projectId, projectId));
  const label = (id) => (id ? labels.get(id) ?? 'unknown' : null);
  if (showsAnAlert.has(name) && !alerts.length) throw new Error('The rank case "' + name + '" was made to show an alert and shows none.');
  const key = (alert) => alert.run + ' ' + alert.trigger;
  const byRun = (left, right) => Number(key(left) > key(right)) - Number(key(left) < key(right));
  return {
    name,
    input: [{ rule: { trigger, sinkId: 'inbox', enabled: !scenario.paused, madeAfterTheRuns: Boolean(scenario.ruleAfter),
      pausedBeforeTheCheck: Boolean(scenario.pauseBeforeCheck) }, runs: scenario.runs.map((run, at) => runInput(scenario, run, at)) }],
    output: {
      queued: jobs.map((job) => label(job.runId)).sort(),
      alerts: alerts.map((alert) => ({ trigger: alert.trigger, run: label(alert.runId), earlierRun: label(alert.baselineRunId),
        previousPosition: alert.previousPosition, currentPosition: alert.currentPosition, observedAt: alert.observedAt.toISOString(),
        delivery: alert.delivery, attempts: alert.attempts, deliveredAt: alert.deliveredAt?.toISOString() ?? null })).sort(byRun),
    },
  };
}

export async function rankFiles(tools, database, worker) {
  const positions = await positionFile(tools);
  const scenarios = pairScenarios(await oldTestSeries(tools));
  const lines = [];
  for (const [index, scenario] of scenarios.entries()) lines.push(await scenarioOutcome(database, worker, index, scenario));
  tools.file('rank-pairs.json', caseFile(['apps/api/src/alert-worker.ts', 'apps/api/migrations/0008_research-alerts.sql',
    'packages/providers/src/vendor-utils.ts'], [
    'Each case stores a project with one rule to the inbox (for rank-changed unless `input` names another kind) and its runs in',
    'this order, as the old tables keep',
    'them (series `' + series + '` unless named). The old trigger queues a check for a run that ends; the old worker evaluates every',
    'check. `queued` names the runs that got a check, `alerts` what the worker wrote, both sorted by run here because the old',
    'reads give them in no defined order. The clock stands one minute after the runs were stored, so an inbox alert is',
    'delivered at that moment. A run with `observationsText` was stored with that JSON text, numbers as written.',
  ], lines));
  return { 'rank-position': positions, 'rank-pairs': lines.length };
}
