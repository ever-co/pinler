// SPDX-License-Identifier: Apache-2.0
// T905: delivery by the old worker (`apps/api/src/alert-worker.ts:161-237`) on a database of this lane with a set clock.
// Each scenario stores one project with one rule for a made-up channel and the alerts it needs, then asks old workers
// to deliver, one claim at a time, moving the clock between claims. After each step it reads the row of the alert:
// state, attempts, the time it may be tried again, the time it was delivered, and whether a lease is held.
import { caseFile } from './messages.mjs';

const start = '2026-10-01T00:00:00.000Z';
const channelId = 'golden-sink';

// A channel of made-up behaviour: `script` answers each delivery in turn ('accept', 'refuse', 'never', a function).
function standInChannel(script) {
  const received = [];
  const signals = [];
  let turn = 0;
  const channel = {
    version: 1, capability: 'receive-research-alert', id: channelId, name: 'Golden sink',
    async deliver(event, { signal }) {
      received.push(event);
      signals.push(signal);
      const answer = script[Math.min(turn, script.length - 1)];
      turn += 1;
      if (answer === 'accept') return;
      if (answer === 'refuse') throw new Error('The made-up channel refused the alert.');
      if (answer === 'never') return new Promise(() => {});
      await answer(event);
    },
  };
  return { channel, received, signals };
}

function grantsOf(channel) {
  const state = { granted: true };
  return { state, sinks: { get: (tenant, id) => (state.granted && id === channelId ? channel : undefined) } };
}

async function storeScenario(database, index, count) {
  const { db, schema } = database;
  const tag = String(index + 1).padStart(12, '0');
  const [project] = await db.insert(schema.projects).values({ id: 'd2000000-0000-4000-8000-' + tag, tenant: 'g26-delivery',
    name: 'Golden delivery ' + index, domain: 'example.org', market: 'US', language: 'en' }).returning();
  const alerts = [];
  const runs = [];
  for (let number = 0; number < count; number += 1) {
    const [run] = await db.insert(schema.runs).values({ id: 'e2000000-0000-4000-8' + String(number).padStart(3, '0') + '-' + tag,
      projectId: project.id, providerId: 'rank-evidence', capability: 'rank', input: { keyword: 'golden keyword' },
      series: 'rank:golden', status: 'failed', observations: [], completedAt: new Date() }).returning();
    runs.push(run.id);
  }
  const [rule] = await db.insert(schema.alertRules).values({ id: 'c2000000-0000-4000-8000-' + tag, projectId: project.id,
    trigger: 'run-failed', sinkId: channelId }).returning();
  for (const [number, runId] of runs.entries()) {
    const [alert] = await db.insert(schema.researchAlerts).values({ id: 'a2000000-0000-4000-8' + String(number).padStart(3, '0') + '-' + tag,
      projectId: project.id, ruleId: rule.id, runId, trigger: 'run-failed', sinkId: channelId, observedAt: new Date(),
      delivery: 'queued' }).returning();
    alerts.push(alert.id);
  }
  return { project: project.id, rule: rule.id, alerts, runs };
}

async function rowsOf(database, ids) {
  const { db, schema, drizzle } = database;
  const rows = await db.select().from(schema.researchAlerts).where(drizzle.inArray(schema.researchAlerts.id, ids));
  rows.sort((left, right) => ids.indexOf(left.id) - ids.indexOf(right.id));
  return rows.map((row) => ({ delivery: row.delivery, attempts: row.attempts, availableAt: row.availableAt.toISOString(),
    deliveredAt: row.deliveredAt?.toISOString() ?? null, lease: row.lease ? 'held' : null }));
}

// The scenarios. Each gets `step(label, act)`, which runs `act` and reads the rows after it.
const scenarios = [
  ['delivered at the first attempt', { script: ['accept'] }, async ({ step, deliver }) => {
    await step('a claim', deliver);
    await step('a claim with nothing left', deliver);
  }],
  ['three failures with both pauses', { script: ['refuse'] }, async ({ step, deliver, tick }) => {
    await step('first attempt', deliver);
    await tick(4_999);
    await step('4.999 seconds later: not yet', deliver);
    await tick(1);
    await step('5 seconds after the first: second attempt', deliver);
    await tick(9_999);
    await step('9.999 seconds later: not yet', deliver);
    await tick(1);
    await step('10 seconds after the second: third attempt', deliver);
    await tick(3_600_000);
    await step('an hour later: a failed alert is never tried again', deliver);
  }],
  ['a failure, then delivered', { script: ['refuse', 'accept'] }, async ({ step, deliver, tick }) => {
    await step('first attempt', deliver);
    await tick(5_000);
    await step('second attempt', deliver);
  }],
  ['a rule paused before the first attempt', { script: ['accept'] }, async ({ step, deliver, pause }) => {
    await pause(false);
    await step('a claim', deliver);
  }],
  ['a rule paused before the third attempt', { script: ['refuse'] }, async ({ step, deliver, tick, pause }) => {
    await step('first attempt', deliver);
    await tick(5_000);
    await step('second attempt', deliver);
    await tick(10_000);
    await pause(false);
    await step('the rule is paused: third claim', deliver);
  }],
  ['a rule paused while the channel delivers', { script: ['pause'] }, async ({ step, deliver }) => {
    await step('the rule is paused during the delivery', deliver);
  }],
  ['a grant withdrawn before the first attempt', { script: ['accept'] }, async ({ step, deliver, grant }) => {
    grant(false);
    await step('a claim', deliver);
    grant(true);
    await step('the grant is back: a suppressed alert waits for a retry', deliver);
  }],
  ['a grant withdrawn after a failure', { script: ['refuse'] }, async ({ step, deliver, tick, grant }) => {
    await step('first attempt', deliver);
    await tick(5_000);
    grant(false);
    await step('second claim without the grant', deliver);
  }],
  ['a channel that never answers', { script: ['never'] }, async ({ step, deliver }) => {
    await step('the deadline of 10 seconds ends the attempt', deliver);
  }],
  ['a server that stops after the channel received the alert', { script: ['accept'] }, async ({ step, deliverOnDying, deliver, tick }) => {
    await step('the first server claims, the channel receives, the server stops', deliverOnDying);
    await tick(59_999);
    await step('59.999 seconds later another server finds nothing', deliver);
    await tick(1);
    await step('one minute after the claim another server delivers again', deliver);
  }],
  ['a server that stops during the third attempt', { script: ['refuse', 'refuse', 'accept'] }, async ({ step, deliver, deliverOnDying, tick }) => {
    await step('first attempt', deliver);
    await tick(5_000);
    await step('second attempt', deliver);
    await tick(10_000);
    await step('the third claim, and the server stops', deliverOnDying);
    await tick(60_000);
    await step('one minute later: the alert is written failed without a call', deliver);
  }],
  ['a slow server whose lease ran out', { script: ['slow', 'accept'] }, async ({ step, deliver, deliverOnPeer, tick, release, reached }) => {
    const first = deliver();
    await reached();
    await tick(60_000);
    await step('one minute after the first claim another server delivers', deliverOnPeer);
    release();
    await step('then the first server ends its delivery', () => first);
  }],
  ['two servers at once', { script: ['together'], count: 2 }, async ({ step, deliverBoth }) => {
    await step('each server claims one alert', deliverBoth);
  }],
  ['an alert that waited a day', { script: ['accept'] }, async ({ step, deliver, tick }) => {
    await tick(86_400_000);
    await step('a day later', deliver);
  }],
  ['an alert that waited eight days', { script: ['accept'] }, async ({ step, deliver, tick }) => {
    await tick(8 * 86_400_000);
    await step('eight days later', deliver);
  }],
];

function withTurns(script, controls) {
  return script.map((answer) => {
    if (answer === 'pause') return () => controls.pause(false);
    if (answer === 'slow') {
      return () => new Promise((resolve) => {
        controls.release = resolve;
        controls.arrived();
      });
    }
    if (answer === 'together') return () => controls.together();
    return answer;
  });
}

// Two deliveries meet before either ends, so each server holds its own claim at the same time.
function meeting(size) {
  const waiting = [];
  return () => new Promise((resolve) => {
    waiting.push(resolve);
    if (waiting.length === size) for (const release of waiting) release();
    setTimeout(resolve, 3_000).unref();
  });
}

async function runScenario(tools, database, peerStore, index, [name, setting, act]) {
  const { AlertWorker } = await tools.old('apps/api/dist/alert-worker.js');
  const { ResearchDatabase } = await tools.old('apps/api/dist/database.js');
  await database.setMoment(start);
  await database.tick(index * 1_000);
  const stored = await storeScenario(database, index, setting.count ?? 1);
  const controls = { together: meeting(2) };
  const arrival = new Promise((resolve) => {
    controls.arrived = resolve;
  });
  const { channel, received, signals } = standInChannel(withTurns(setting.script, controls));
  const { state, sinks } = grantsOf(channel);
  const worker = new AlertWorker(database.store, sinks);
  const peer = new AlertWorker(peerStore, sinks);
  controls.pause = async (enabled) => {
    await database.db.update(database.schema.alertRules).set({ enabled }).where(database.drizzle.eq(database.schema.alertRules.id, stored.rule));
  };
  const steps = [];
  const names = new Map([[stored.project, '<project>'], [stored.rule, '<rule>'],
    ...stored.alerts.map((id, at) => [id, '<alert ' + (at + 1) + '>']), ...stored.runs.map((id, at) => [id, '<run ' + (at + 1) + '>'])]);
  const step = async (label, run) => {
    const at = database.now();
    let answer;
    try {
      answer = { claimed: await run() };
    } catch (error) {
      // The query text of the error carries the lease, a new random id each run; its cause says why the server stopped.
      answer = { stopped: error.cause?.message ?? error.message.split('\nparams:')[0] };
    }
    steps.push({ step: label, at, ...answer, received: received.length, rows: await rowsOf(database, stored.alerts) });
  };
  const deliverOnDying = async () => {
    const dying = await ResearchDatabase.connect();
    const server = new AlertWorker(dying, { get: (tenant, id) => {
      const found = sinks.get(tenant, id);
      if (!found) return found;
      return { ...found, async deliver(event, context) {
        await found.deliver(event, context);
        await dying.onApplicationShutdown();
      } };
    } });
    return server.deliver();
  };
  await act({
    step,
    deliver: () => worker.deliver(),
    deliverOnDying,
    deliverOnPeer: () => peer.deliver(),
    reached: () => arrival,
    deliverBoth: async () => (await Promise.all([worker.deliver(), peer.deliver()])),
    tick: (milliseconds) => database.tick(milliseconds),
    pause: controls.pause,
    grant: (granted) => {
      state.granted = granted;
    },
    release: () => controls.release(),
  });
  await database.raw.query('delete from research_alerts where project_id = $1', [stored.project]);
  const events = received.map((event) => JSON.stringify(event, (key, value) => names.get(value) ?? value)).sort().map((text) => JSON.parse(text));
  const deadline = signals.filter((signal) => signal.aborted).map((signal) => signal.reason?.name ?? String(signal.reason));
  return { name, input: [{ channel: setting.script, alerts: stored.alerts.length }],
    output: { steps, events, endedByTheDeadline: deadline } };
}

// One wake of the old worker (`alert-worker.ts:77-84`): at most 20 checks, then at most 10 deliveries. 21 failed runs
// end while a rule for failed runs to the made-up channel is on, so the old trigger queues 21 checks.
async function wakeCase(tools, database, index) {
  const { AlertWorker } = await tools.old('apps/api/dist/alert-worker.js');
  const { db, schema, drizzle, raw } = database;
  await database.setMoment(start);
  await database.tick(index * 1_000);
  const tag = String(index + 1).padStart(12, '0');
  const [project] = await db.insert(schema.projects).values({ id: 'd2000000-0000-4000-8000-' + tag, tenant: 'g26-delivery',
    name: 'Golden delivery ' + index, domain: 'example.org', market: 'US', language: 'en' }).returning();
  await db.insert(schema.alertRules).values({ id: 'c2000000-0000-4000-8000-' + tag, projectId: project.id, trigger: 'run-failed',
    sinkId: channelId });
  for (let number = 0; number < 21; number += 1) {
    await db.insert(schema.runs).values({ id: 'e2000000-0000-4000-8' + String(number).padStart(3, '0') + '-' + tag,
      projectId: project.id, providerId: 'rank-evidence', capability: 'rank', input: { keyword: 'golden keyword' },
      series: 'rank:golden', status: 'failed', observations: [], completedAt: new Date() });
  }
  const { channel, received } = standInChannel(['accept']);
  const worker = new AlertWorker(database.store, grantsOf(channel).sinks);
  const counts = async () => {
    const checks = await raw.query('select count(*)::int as left from alert_jobs j join alert_rules r on r.id = j.rule_id'
      + ' where r.project_id = $1 and not j.processed', [project.id]);
    const alerts = await db.select().from(schema.researchAlerts).where(drizzle.eq(schema.researchAlerts.projectId, project.id));
    const byState = {};
    for (const state of ['queued', 'delivering', 'delivered', 'failed', 'suppressed']) {
      const count = alerts.filter((row) => row.delivery === state).length;
      if (count) byState[state] = count;
    }
    return { checksLeft: checks.rows[0].left, alerts: byState };
  };
  const steps = [{ step: 'before the first wake', at: database.now(), received: received.length, ...(await counts()) }];
  for (const label of ['first wake', 'second wake', 'third wake']) {
    await worker.wake();
    steps.push({ step: label, at: database.now(), received: received.length, ...(await counts()) });
  }
  if (!steps.at(-1).alerts.delivered) throw new Error('The wake case delivered nothing.');
  await raw.query('delete from research_alerts where project_id = $1', [project.id]);
  return { name: 'one wake handles at most 20 checks and 10 deliveries', input: [{ channel: ['accept'], failedRuns: 21 }],
    output: { steps } };
}

export async function deliveryFiles(tools, database) {
  const lines = [];
  const peerStore = await database.anotherStore();
  for (const [index, scenario] of scenarios.entries()) lines.push(await runScenario(tools, database, peerStore, index, scenario));
  for (const line of lines) {
    const changed = line.output.steps.some((step) => step.rows.some((row) => row.delivery !== 'queued' || row.attempts > 0));
    if (!changed) throw new Error('The delivery case "' + line.name + '" never moved its alert.');
  }
  lines.push(await wakeCase(tools, database, scenarios.length));
  tools.file('delivery.json', caseFile(['apps/api/src/alert-worker.ts'], [
    'Each case stores one project (`<project>`) with one rule (`<rule>`) for the made-up channel `' + channelId + '` and its',
    'alerts, queued at the moment of the first step, then lets old workers claim them one at a time (`claimed` is what a claim',
    'returned: true when it handled an alert, false when none was due). `channel` lists how the made-up channel answers each',
    'call: accept, refuse, never (no answer), pause (the rule is paused while it delivers), slow (answers when told),',
    'together (waits for the other server). After each step `rows` holds the alerts as the database keeps them; `received`',
    'counts the calls the channel got; `stopped` is the error a server met when it stopped. The clock starts at ' + start + ',',
    'one second later for each case, and only moves where a step says so. `endedByTheDeadline` names the abort reasons the',
    'channel saw. The deadline of 10 seconds is real time. `events` are the calls the channel got, sorted as text, since two',
    'servers at once may reach it in either order. The last case wakes one worker three times and counts the checks left',
    'and the alerts by state after each wake.',
  ], lines));
  return { delivery: lines.length };
}
