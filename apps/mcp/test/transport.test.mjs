import { commercialResearchChecks } from './fixtures/commercial-checks.mjs';
import { sourceTools } from './fixtures/source-tools.mjs';
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { once } from 'node:events';
import { randomBytes } from 'node:crypto';
import { createServer } from 'node:net';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StreamableHTTPClientTransport } from '@modelcontextprotocol/sdk/client/streamableHttp.js';

async function freePort() {
  const socket = createServer();
  socket.listen(0, '127.0.0.1');
  await once(socket, 'listening');
  const port = socket.address().port;
  await new Promise((resolve) => socket.close(resolve));
  return port;
}
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
async function waitFor(check, timeout = 25000, child) {
  const until = Date.now() + timeout;
  while (Date.now() < until) {
    if (child && (child.exitCode !== null || child.signalCode !== null)) {
      throw new Error('Acceptance subprocess exited before readiness (' + (child.signalCode ?? child.exitCode) + ').');
    }
    try {
      const v = await check();
      if (v) return v;
    } catch {}
    await pause(200);
  }
  throw new Error('Timed out waiting for the local acceptance service.');
}
test(
  'MCP research round trip uses the real scoped API, database, providers and brief',
  { timeout: 360000 },
  async (t) => {
    const root = fileURLToPath(new URL('../../../', import.meta.url));
    const apiPort = await freePort(),
      mcpPort = await freePort(),
      base = 'http://127.0.0.1:' + apiPort;
    const token = randomBytes(32).toString('hex'),
      other = randomBytes(32).toString('hex');
    const env = {
      ...process.env,
      PINLER_API_KEYS: JSON.stringify({ transporttest: token, other }),
      PINLER_DATA_DIR: 'memory://',
      PINLER_API_HOST: '127.0.0.1',
      PINLER_API_PORT: String(apiPort),
      PINLER_API_URL: base + '/v1',
      PINLER_MCP_HOST: '127.0.0.1',
      PINLER_MCP_PORT: String(mcpPort),
      DATAFORSEO_LOGIN: 'fixture',
      DATAFORSEO_PASSWORD: 'local-only',
      SERPAPI_KEY: 'answer-fixture',
      PINLER_PROVIDER_MODULES: [
        fileURLToPath(new URL('../../web/tests/fixtures/rank-evidence.cjs', import.meta.url)),
        fileURLToPath(new URL('./fixtures/tenant-connection.cjs', import.meta.url)),
      ].join(','),
      PINLER_CREDENTIALS_SECRET: randomBytes(32).toString('base64url'),
      PINLER_PUBLIC_URL: 'http://localhost:4311',
      PINLER_RULE_MODULES: '',
      // A form destination prepares without reading GitHub, so this round trip stays offline.
      PINLER_DESTINATION_FILES: fileURLToPath(new URL('./fixtures/destination-form.json', import.meta.url)),
    };
    delete env.DATABASE_URL;
    // A writing model the operator connected would spend real tokens in this round trip.
    delete env.ANTHROPIC_API_KEY;
    delete env.PINLER_DB_DRIVER;
    // Opt in only with an isolated acceptance database. Never use an operator's ordinary DATABASE_URL.
    if (process.env.PINLER_TEST_DATABASE_URL) env.DATABASE_URL = process.env.PINLER_TEST_DATABASE_URL;
    const processes = [];
    t.after(async () => {
      for (const child of processes.reverse()) {
        if (child.exitCode === null && child.signalCode === null) {
          const done = once(child, 'exit');
          child.kill();
          await done;
        }
      }
    });
    for (const [entry, url] of [
      ['apps/api/dist/main.js', base + '/health'],
      ['apps/mcp/dist/main.js', 'http://127.0.0.1:' + mcpPort + '/health'],
    ]) {
      const args = entry === 'apps/api/dist/main.js'
        ? ['--import', './apps/mcp/test/fixtures/commercial-fetch.mjs', entry] : [entry];
      processes.push(
        spawn(process.execPath, args, { cwd: root, env, stdio: 'ignore', windowsHide: true }),
      );
      // The API starts a real PostgreSQL engine and applies migrations. Cold CI
      // runners may still be starting the other workspace test processes: 60 s was not enough while the whole
      // workspace's tests ran beside it (develop a14f49e4).
      await waitFor(async () => (await fetch(url)).ok, 150000, processes.at(-1));
    }
    const project = await (
      await fetch(base + '/v1/projects', {
        method: 'POST',
        headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json' },
        body: JSON.stringify({
          name: 'Transport evidence',
          domain: 'example.org',
          market: 'US',
          language: 'en',
        }),
      })
    ).json();
    assert.ok(project.id);
    const url = new URL('http://127.0.0.1:' + mcpPort + '/mcp');
    assert.equal(
      (await fetch(url, { method: 'POST', body: '{}', headers: { 'content-type': 'application/json' } }))
        .status,
      401,
    );
    const client = new Client({ name: 'research-acceptance', version: '1' });
    t.after(() => client.close());
    await client.connect(
      new StreamableHTTPClientTransport(url, {
        requestInit: { headers: { authorization: 'Bearer ' + token } },
      }),
    );
    const names = (await client.listTools()).tools.map((t) => t.name);
    assert.ok(
      names.includes('run_research') && names.includes('create_brief') && names.includes('get_dashboard'),
    );
    assert.deepEqual(sourceTools().filter((name) => !names.includes(name)), []);
    const call = async (name, args = {}) => {
      const output = await client.callTool({ name, arguments: args });
      assert.ok(!output.isError, JSON.stringify(output.content));
      return JSON.parse(output.content[0].text);
    };
    assert.ok(names.includes('estimate_research'));
    const usageBeforeEstimate = await call('get_usage');
    const estimate = await call('estimate_research', { projectId: project.id, providerId: 'searchapi',
      capability: 'keywords', input: { keyword: 'bicycle repairs' } });
    assert.equal(estimate.plannedCalls, 1);
    assert.equal(estimate.cost, null);
    assert.deepEqual(await call('get_usage'), usageBeforeEstimate);
    assert.deepEqual(await call('list_runs', { projectId: project.id }), []);
    const packs = await call('list_research_packs', { projectId: project.id });
    assert.ok(packs.some(pack => pack.id === 'retail-discovery' && pack.compatible));
    const pack = { projectId: project.id, packId: 'retail-discovery' };
    const preview = await call('preview_research_pack', pack);
    assert.equal(preview.checks[0].input.keyword, 'example.org return policy');
    assert.equal((await call('apply_research_pack', { ...pack, revision: preview.revision })).created, 3);
    assert.equal((await call('apply_research_pack', { ...pack, revision: preview.revision })).created, 0);
    const saved = await call('create_saved_view', {
      projectId: project.id,
      name: 'Pinler audit review',
      report: 'audit-history',
      filters: {},
      requestKey: 'saved-transport',
    });
    const active = await call('list_saved_views', { projectId: project.id });
    assert.ok(active.items.some((view) => view.id === saved.id));
    const selected = { projectId: project.id, viewId: saved.id };
    const renamed = await call('update_saved_view', {
      ...selected, revision: saved.revision, name: 'Monthly review',
    });
    assert.equal((await call('get_saved_view', selected)).name, 'Monthly review');
    const archived = await call('update_saved_view', { ...selected, revision: renamed.revision, archived: true });
    assert.ok(archived.archivedAt);
    const req = {
      projectId: project.id,
      providerId: 'page-audit',
      capability: 'audit',
      input: { pageRule: 'structured-page-evidence',
        html: '<html><body><h2>What is it?</h2><script type="application/ld+json">{"@context":"https://schema.org","@type":"FAQPage","mainEntity":{"@type":"Question","name":"What is it?"}}</script></body></html>' },
      requestKey: 'transport-sample',
    };
    const scope = { projectId: project.id };
    assert.deepEqual(await call('list_research_alerts', scope), []);
    const [inboxSink] = await call('list_alert_sinks', scope);
    assert.deepEqual(inboxSink, {
      id: 'inbox', name: 'Project inbox', version: 1, capability: 'receive-research-alert', external: false,
    });
    const alertRule=await call('create_alert_rule',{...scope,trigger:'run-failed',sinkId:'inbox'});
    assert.equal((await call('list_alert_rules',scope))[0].id,alertRule.id);
    const weekly = await call('create_alert_rule', { ...scope, trigger: 'submissions-weekly', sinkId: 'inbox' });
    assert.equal(weekly.trigger, 'submissions-weekly');
    assert.equal((await call('set_alert_rule_state', { ...scope, ruleId: weekly.id, enabled: false })).enabled, false);
    const failedCheck = await call('run_research', { ...req, input: { html:'' }, requestKey:'alert-failure' });
    const [inboxAlert] = await waitFor(async () => {
      const inbox = await call('list_research_alerts', scope);
      return inbox.length && inbox;
    });
    assert.equal(inboxAlert.runId, failedCheck.id);
    assert.equal((await call('get_run', { ...scope, runId:inboxAlert.runId })).status, 'failed');
    assert.ok((await call('mark_research_alert_read', { ...scope, alertId:inboxAlert.id })).readAt);
    assert.equal((await call('set_alert_rule_state',{...scope,ruleId:alertRule.id,enabled:false})).enabled,false);
    const run = await call('run_research', req);
    assert.equal((await call('run_research', req)).id, run.id);
    const complete = await waitFor(async () => {
      const r = await call('get_run', { projectId: project.id, runId: run.id });
      return r.status === 'completed' && r;
    });
    assert.ok(complete.observations.length > 0);
    assert.ok(complete.recommendations.length > 0);
    const history = await call('list_audit_history', { projectId: project.id, limit: 1 });
    assert.equal(history.items[0].id, run.id);
    const followUp = await call('run_research', { ...req, requestKey: 'transport-follow-up',
      input: { ...req.input, html: '<html><title>Recorded guide</title><body>Reference page</body></html>' } });
    await waitFor(async () => (await call('get_run', { projectId: project.id, runId: followUp.id })).status === 'completed');
    const comparison = await call('compare_audit_findings', { projectId: project.id, baselineId: run.id, currentId: followUp.id });
    assert.ok(comparison.pages[0].findings.some(f => f.state === 'no-longer-reported' && f.currentEvidence.length));
    const campaignQuery = { projectId: project.id, anchorRunId: run.id, limit: 1 };
    const usageBeforeCampaign = await call('get_usage');
    const campaign = await call('get_audit_campaign', campaignQuery);
    assert.equal(campaign.anchorRunId, run.id);
    assert.equal(campaign.hasMore, true);
    assert.equal(campaign.items[0].runId, followUp.id);
    assert.equal(campaign.items[0].comparison.baselineRunId, run.id);
    const ceased = comparison.pages.flatMap(page => page.findings).filter(f => f.state === 'no-longer-reported');
    assert.equal(campaign.items[0].comparison.noLongerReported, ceased.length);
    const older = await call('get_audit_campaign', { ...campaignQuery, offset: 1 });
    assert.equal(older.items[0].runId, run.id);
    assert.deepEqual(await call('get_usage'), usageBeforeCampaign);
    const brief = await call('create_brief', { projectId: project.id, runId: run.id });
    const missing = brief.recommendations.find((r) => r.title === 'Review Question acceptedAnswer');
    assert.equal(brief.observations[missing.evidence[0]].details.nodePointer, '/mainEntity');
    assert.equal(brief.runId, run.id);
    const visibility = { projectId: project.id, providerId: 'answer-evidence', capability: 'answers',
      input: { prompt: 'Which bicycle fits a touring route?', engine: 'Recorded surface', answer: 'A touring bicycle.',
        comparisonDomains: 'rival.example', citations: ['https://rival.example/guide'] }, requestKey: 'topic-report' };
    const sample = await call('run_research', visibility);
    await waitFor(async () => (await call('get_run', {projectId: project.id, runId: sample.id})).status === 'completed');
    const catalog = await call('list_reports', { projectId: project.id });
    assert.ok(catalog.reports.some(report => report.id === 'answer-topic-gaps' && report.version === 1));
    const topics = await call('get_report', { projectId: project.id, reportId: 'answer-topic-gaps', evidenceLimit: 1 });
    assert.equal(topics.groups[0].question, visibility.input.prompt);
    assert.equal(topics.groups[0].evidence[0].runId, sample.id);
    assert.equal(topics.groups[0].evidence[0].citationHost, 'rival.example');
    const agencyPath = '/v1/projects/' + project.id + '/agency-reports';
    const managed = await (await fetch(base + agencyPath, {method:'POST',headers:{authorization:'Bearer '+token,
      'content-type':'application/json'},body:JSON.stringify({title:'Transport coverage'})})).json();
    assert.ok((await call('list_agency_reports', {projectId:project.id})).some(r=>r.id===managed.id));
    assert.equal((await call('get_agency_coverage', {projectId:project.id,reportId:managed.id})).totalSources,0);
    assert.ok((await call('list_briefs', { projectId: project.id })).some((b) => b.id === brief.id));
    const dates = { baselineFrom: '2024-02-01', baselineTo: '2024-02-29',
      currentFrom: '2024-03-01', currentTo: '2024-03-31' };
    const captured = { projectId: project.id, providerId: 'answer-evidence', capability: 'answers' };
    for (const [observedAt, answer, citations] of [
      ['2024-02-28T10:00:00Z', 'Example is mentioned.', []],
      ['2024-03-08T10:00:00Z', 'No brand appears.', undefined],
    ]) {
      const submitted = await call('run_research', { ...captured, requestKey: 'cohort-' + observedAt, input: { prompt: 'Which sources appear?',
        engine: 'Recorded surface', brand: 'Example', observedAt, answer, ...(citations ? { citations } : {}) } });
      await waitFor(async () => (await call('get_run', { projectId: project.id, runId: submitted.id })).status === 'completed');
    }
    const cohorts = await call('compare_answer_cohorts', { projectId: project.id, ...dates });
    assert.equal(cohorts.baseline.mention.positive, 1);
    assert.deepEqual(cohorts.baseline.citation, { positive: 0, known: 1, unknown: 0 });
    assert.deepEqual(cohorts.current.citation, { positive: 0, known: 0, unknown: 1 });
    assert.equal(cohorts.groups[0].model, null);
    assert.equal(cohorts.groups[0].comparison.mentionDeltaPp, null);
    const sourceRun = await call('get_run', { projectId: project.id, runId: cohorts.current.evidence[0].runId });
    assert.equal(sourceRun.providerId, 'answer-evidence');
    const otherClient = new Client({ name: 'separate-tenant', version: '1' });
    t.after(() => otherClient.close());
    await otherClient.connect(
      new StreamableHTTPClientTransport(url, {
        requestInit: { headers: { authorization: 'Bearer ' + other } },
      }),
    );
    const forbidden = await otherClient.callTool({
      name: 'get_run',
      arguments: { projectId: project.id, runId: run.id },
    });
    assert.equal((await otherClient.callTool({name:'list_research_alerts',arguments:scope})).isError,true);
    assert.equal((await otherClient.callTool({
      name: 'compare_answer_cohorts', arguments: { projectId: project.id, ...dates },
    })).isError, true);
    assert.equal(forbidden.isError, true);
    const deniedReport = await otherClient.callTool({name: 'get_report', arguments: {projectId: project.id, reportId: 'answer-topic-gaps'}});
    assert.equal(deniedReport.isError, true);
    const deniedAgency = await otherClient.callTool({name:'get_agency_coverage',arguments:{projectId:project.id,reportId:managed.id}});
    assert.equal(deniedAgency.isError,true);
    await t.test('commercial research through the scoped API and MCP', () =>
      commercialResearchChecks(call, waitFor, project.id, otherClient));
    await t.test('answer tools estimate the ceiling and return actual submission counts', async () => {
      const request = { ...scope, providerId: 'serpapi', capability: 'answers',
        input: { engine: 'google_ai_overview', prompt: 'Transport overview?' } };
      const before = await call('get_usage');
      assert.equal((await call('estimate_research', request)).plannedCalls, 2);
      assert.equal((await call('estimate_research', { ...request, input: { ...request.input, engine: 'google_ai_mode' } })).plannedCalls, 1);
      assert.deepEqual(await call('get_usage'), before);
      const args = { ...request, requestKey: 'continued-answer' };
      const { id } = await call('run_research', args);
      const result = await waitFor(async () => {
        const run = await call('get_run', { ...scope, runId: id });
        return run.status === 'completed' && run;
      });
      const receipt = result.observations.find(o => o.kind === 'collection-receipt');
      assert.deepEqual([receipt.details.plannedCalls, receipt.details.attemptedCalls, receipt.details.archiveReads], [2, 2, 0]);
      assert.equal((await call('run_research', args)).id, id);
      assert.equal((await call('get_usage')).reservedUnits, before.reservedUnits + 2);
    });
    const discovery = await call('run_research', { ...scope, providerId: 'rank-archive-fixture', capability: 'keywords',
      input: {}, requestKey: 'stored-keywords' });
    await waitFor(async () => (await call('get_run', { ...scope, runId: discovery.id })).status === 'completed');
    const source = { ...scope, runId: discovery.id, observationIndex: 1 };
    const draft = await call('prepare_keyword_rank_watch', source);
    assert.equal(draft.keyword, 'installation guide costs');
    assert.ok(draft.providers.some(p => p.id === 'rank-archive-fixture'));
    const beforeWatch = await call('get_usage');
    const watch = { ...source, providerId: 'rank-archive-fixture' };
    const rankWatch = await call('save_keyword_rank_watch', watch);
    assert.equal(rankWatch.sourceObservation, 1);
    assert.equal(rankWatch.sourceRunId, discovery.id);
    assert.equal((await call('save_keyword_rank_watch', watch)).id, rankWatch.id);
    assert.ok((await call('list_watchlist', scope)).some(item => item.id === rankWatch.id && item.input.keyword === draft.keyword));
    assert.deepEqual(await call('get_usage'), beforeWatch);
    assert.equal((await otherClient.callTool({ name: 'prepare_keyword_rank_watch', arguments: source })).isError, true);
    assert.equal((await otherClient.callTool({ name: 'save_keyword_rank_watch', arguments: watch })).isError, true);
    await t.test('project tools create and read a project in the caller workspace', async () => {
      const created = await call('create_project', { name: 'Agent project', domain: 'agent.example.org' });
      assert.deepEqual([created.market, created.language], ['US', 'en']);
      assert.equal((await call('get_project', { projectId: created.id })).domain, 'agent.example.org');
      const denied = await otherClient.callTool({ name: 'get_project', arguments: { projectId: created.id } });
      assert.equal(denied.isError, true);
    });
    await t.test('estimate list returns saved estimates to their own workspace only', async () => {
      const saved = await call('list_estimates', { ...scope, limit: 200 });
      assert.ok(saved.some((item) => item.id === estimate.id));
      assert.equal((await otherClient.callTool({ name: 'list_estimates', arguments: scope })).isError, true);
    });
    await t.test('schedule tools create, list and pause a recurring check', async () => {
      // A live page check: an imported HTML snapshot can only be measured on demand.
      const job = { ...scope, providerId: req.providerId, capability: req.capability, input: { url: 'https://example.org/' } };
      const schedule = await call('create_schedule', { ...job, intervalMinutes: 1440 });
      assert.equal(schedule.intervalMinutes, 1440);
      const misspelled = await client.callTool({ name: 'create_schedule', arguments: { ...job, capability: 'Audit', intervalMinutes: 1440 } });
      assert.equal(misspelled.isError, true);
      assert.match(misspelled.content[0].text, /capability/);
      const listed = await call('list_schedules', scope);
      assert.ok(listed.some((item) => item.id === schedule.id && item.enabled));
      const selected = { ...scope, scheduleId: schedule.id };
      assert.equal((await call('update_schedule', { ...selected, enabled: false })).enabled, false);
      const denied = await otherClient.callTool({ name: 'update_schedule', arguments: { ...selected, enabled: true } });
      assert.equal(denied.isError, true);
    });
    await t.test('watch tools save, run and schedule a stored check', async () => {
      const watch = { ...scope, kind: 'page', providerId: req.providerId, capability: req.capability };
      const item = await call('save_watch', { ...watch, name: 'Agent audit', input: req.input });
      assert.ok((await call('list_watchlist', scope)).some((saved) => saved.id === item.id));
      const selected = { ...scope, itemId: item.id };
      const queued = await call('run_watch', { ...selected, requestKey: 'agent-watch' });
      assert.equal((await call('run_watch', { ...selected, requestKey: 'agent-watch' })).id, queued.id);
      await waitFor(async () => (await call('get_run', { ...scope, runId: queued.id })).status === 'completed');
      const live = await call('save_watch', { ...watch, name: 'Agent live audit', input: { url: 'https://example.org/' } });
      const scheduled = await call('schedule_watch', { ...scope, itemId: live.id, intervalMinutes: 60 });
      assert.equal(scheduled.intervalMinutes, 60);
      const denied = await otherClient.callTool({ name: 'run_watch', arguments: { ...selected, requestKey: 'denied' } });
      assert.equal(denied.isError, true);
    });
    await t.test('prospect tools import, skip and block sites worth asking for a mention', async () => {
      const imported = await call('import_prospects', { ...scope, addresses: ['news.example.net/roundup', 'not an address'],
        note: 'From a newsletter' });
      assert.deepEqual([imported.added, imported.refused.map((item) => item.line)], [1, ['not an address']]);
      const listed = await call('list_prospects', { ...scope, reason: 'imported' });
      assert.equal(listed.total, 1);
      const [prospect] = listed.prospects;
      assert.equal(prospect.address, 'https://news.example.net/roundup');
      const selected = { ...scope, prospectId: prospect.id };
      assert.equal((await call('update_prospect', { ...selected, state: 'skipped', skipReason: 'Not about research' })).state,
        'skipped');
      assert.equal((await call('get_prospect', selected)).skipReason, 'Not about research');
      assert.equal(typeof (await call('refresh_prospects', scope)).added, 'number');
      assert.equal((await call('get_outreach_targeting', scope)).revision, 0);
      const saving = (await client.listTools()).tools.find((tool) => tool.name === 'save_outreach_targeting');
      assert.deepEqual(saving.inputSchema.properties.skipReasons.items.enum, ['cited', 'link-gap', 'ranking-list', 'imported']);
      const targeting = await call('save_outreach_targeting', { ...scope, revision: 0, skipReasons: ['ranking-list'],
        languages: ['en'] });
      assert.deepEqual([targeting.revision, targeting.skipReasons], [1, ['ranking-list']]);
      assert.deepEqual((await call('block_domains', { ...scope, domains: ['example.net'] })).domains, ['example.net']);
      assert.deepEqual((await call('list_blocked_domains', scope)).domains, ['example.net']);
      assert.deepEqual((await call('unblock_domains', { ...scope, domains: ['example.net'] })).domains, []);
      assert.equal((await otherClient.callTool({ name: 'list_prospects', arguments: scope })).isError, true);
    });
    await t.test('pitch tools keep the sender and refuse a pitch to a prospect nobody shortlisted', async () => {
      const [prospect] = (await call('list_prospects', { ...scope, state: 'skipped' })).prospects;
      const selected = { ...scope, prospectId: prospect.id };
      assert.deepEqual(await call('list_prospect_contacts', selected),
        { prospectId: prospect.id, state: null, checkedAt: null, contacts: [] });
      assert.equal((await call('get_outreach_sender', scope)).sender, null);
      const saved = await call('save_outreach_sender', { ...scope, name: 'Alex Example', postalAddress: null });
      assert.deepEqual([saved.sender.name, saved.sender.postalAddress, saved.pitchesUpdated], ['Alex Example', null, 0]);
      assert.equal((await call('get_outreach_sender', scope)).sender.name, 'Alex Example');
      const refused = await client.callTool({ name: 'prepare_pitch', arguments: selected });
      assert.equal(refused.isError, true);
      assert.match(refused.content[0].text, /HTTP 409/);
      const listed = await call('list_pitches', { ...scope, prospectId: prospect.id });
      assert.deepEqual([listed.total, listed.counts.draft], [0, 0]);
      const missing = { ...scope, pitchId: '00000000-0000-4000-8000-000000000000' };
      assert.equal((await client.callTool({ name: 'get_pitch', arguments: missing })).isError, true);
      const tools = (await client.listTools()).tools;
      const recording = tools.find((tool) => tool.name === 'record_pitch_sent');
      assert.deepEqual(recording.inputSchema.required, ['projectId', 'pitchId', 'contentHash', 'via']);
      assert.match(tools.find((tool) => tool.name === 'write_pitch').description, /so ask the person first/);
      assert.equal((await otherClient.callTool({ name: 'get_outreach_sender', arguments: scope })).isError, true);
    });
    await t.test('outreach tools keep the follow-up settings and list no thread before a pitch is sent', async () => {
      assert.deepEqual(await call('get_follow_up_settings', scope), { days: 5, limit: 2 });
      assert.deepEqual(await call('save_follow_up_settings', { ...scope, days: 7, limit: 1 }), { days: 7, limit: 1 });
      assert.deepEqual(await call('get_follow_up_settings', scope), { days: 7, limit: 1 });
      const listed = await call('list_outreach', scope);
      assert.deepEqual([listed.total, listed.followUpsDue, listed.followUpSettings], [0, 0, { days: 7, limit: 1 }]);
      const missing = { ...scope, threadId: '00000000-0000-4000-8000-000000000000' };
      const unknown = await client.callTool({ name: 'get_outreach_thread', arguments: missing });
      assert.equal(unknown.isError, true);
      assert.match(unknown.content[0].text, /HTTP 404/);
      const reply = await client.callTool({ name: 'record_outreach_reply', arguments: { ...missing, text: 'Thanks!' } });
      assert.match(reply.content[0].text, /HTTP 404/);
      const removed = await client.callTool({ name: 'delete_outreach_reply',
        arguments: { ...missing, replyId: '00000000-0000-4000-8000-000000000001' } });
      assert.match(removed.content[0].text, /HTTP 404/);
      assert.equal((await otherClient.callTool({ name: 'list_outreach', arguments: scope })).isError, true);
    });
    await t.test('action tool records a decision on a recommended action', async () => {
      const [action] = await call('list_actions', scope);
      const selected = { ...scope, actionId: action.id };
      const updated = await call('update_action', { ...selected, status: 'in_progress', owner: 'Alex Example' });
      assert.deepEqual([updated.status, updated.owner], ['in_progress', 'Alex Example']);
      assert.equal((await call('update_action', { ...selected, owner: null })).owner, null);
      const unverified = await client.callTool({ name: 'update_action', arguments: { ...selected, status: 'verified' } });
      assert.equal(unverified.isError, true);
      assert.match(unverified.content[0].text, /HTTP 409: A later completed measurement is required/);
      const denied = await otherClient.callTool({ name: 'update_action', arguments: { ...selected, status: 'dismissed' } });
      assert.equal(denied.isError, true);
    });
    await t.test('agency tools invite, approve, share and withdraw across two workspaces', async () => {
      const otherCall = async (name, args = {}) => {
        const output = await otherClient.callTool({ name, arguments: args });
        assert.ok(!output.isError, JSON.stringify(output.content));
        return JSON.parse(output.content[0].text);
      };
      const report = await call('create_agency_report', { ...scope, title: 'Agent agency report' });
      const owned = { ...scope, reportId: report.id };
      const { token } = await call('issue_agency_invitation', owned);
      const source = await otherCall('create_project', { name: 'Agent source', domain: 'source.example.org' });
      const invited = { projectId: source.id, token };
      assert.equal((await otherCall('preview_agency_invitation', invited)).id, report.id);
      const approval = await otherCall('approve_agency_source', { ...invited, reportId: report.id, label: 'North store' });
      const approvals = await otherCall('list_agency_approvals', { projectId: source.id });
      assert.ok(approvals.some((item) => item.approvalId === approval.approvalId));
      const [listed] = await call('list_agency_sources', owned);
      assert.equal(listed.label, 'North store');
      const share = await call('issue_agency_share', { ...owned, approvalIds: [approval.approvalId], hours: 24 });
      assert.match(share.token, /^pshr_/);
      const repeated = { ...owned, approvalIds: [approval.approvalId, approval.approvalId] };
      const duplicate = await client.callTool({ name: 'issue_agency_share', arguments: repeated });
      assert.equal(duplicate.isError, true);
      assert.match(duplicate.content[0].text, /approvalIds/);
      assert.equal((await call('revoke_agency_share', owned)).revoked, true);
      assert.equal((await call('revoke_agency_invitation', owned)).revoked, true);
      assert.equal((await otherClient.callTool({ name: 'preview_agency_invitation', arguments: invited })).isError, true);
      assert.equal((await otherClient.callTool({ name: 'issue_agency_invitation', arguments: owned })).isError, true);
      const withdrawn = { projectId: source.id, approvalId: approval.approvalId };
      assert.equal((await otherCall('withdraw_agency_approval', withdrawn)).revoked, true);
      assert.deepEqual(await call('list_agency_sources', owned), []);
    });
    await t.test('provider tools refuse secrets and change plain settings', async () => {
      const provider = { providerId: 'tenant-connection-fixture' };
      assert.equal((await call('get_provider_settings', provider)).configured, false);
      const link = await call('connect_provider', provider);
      assert.equal(link.url, 'http://localhost:4311/providers#provider-tenant-connection-fixture');
      const secret = { ...provider, values: { apiKey: 'typed-into-an-agent' } };
      const refused = await client.callTool({ name: 'update_provider_settings', arguments: secret });
      assert.equal(refused.isError, true);
      assert.match(refused.content[0].text, /connect_provider/);
      const changed = await call('update_provider_settings', { ...provider, enabled: true, values: { model: 'compact' } });
      assert.deepEqual([changed.enabled, changed.values.model, changed.storedKeys], [true, 'compact', ['model']]);
      const otherSettings = await otherClient.callTool({ name: 'get_provider_settings', arguments: provider });
      assert.deepEqual(JSON.parse(otherSettings.content[0].text).storedKeys, []);
      const cleared = await call('disconnect_provider', provider);
      assert.deepEqual([cleared.enabled, cleared.storedKeys], [false, []]);
      const missing = await client.callTool({ name: 'connect_provider', arguments: { providerId: 'missing-provider' } });
      assert.equal(missing.isError, true);
      const notGoogle = await client.callTool({ name: 'list_reporting_properties', arguments: provider });
      assert.equal(notGoogle.isError, true);
    });
    await t.test('the mini-tool writer refuses until a writing model is connected', async () => {
      const selected = { projectId: project.id };
      const added = await call('add_content_headlines', { ...selected, headlines: [{ headline: 'What a missed haircut costs' }] });
      const words = Array.from({ length: 320 }, (_, index) => 'word' + index).join(' ');
      const draft = await call('submit_article_draft', { ...selected, headlineId: added.inserted[0].id,
        metaDescription: 'What a missed haircut costs a salon in a year, and the deposit habits that bring the empty chairs back.',
        markdown: 'Every empty chair costs a slot.\n\n## Deposits\n\n' + words });
      const ask = { ...selected, articleId: draft.id, writerId: 'claude', description: 'A no-show cost calculator for salons' };
      const refused = await client.callTool({ name: 'write_article_tool', arguments: ask });
      assert.equal(refused.isError, true);
      assert.match(refused.content[0].text, /HTTP 409: Connect Claude with an API key first\./);
      assert.equal((await call('get_content_article', { ...selected, articleId: draft.id })).toolWriting, null);
      const elsewhere = await otherClient.callTool({ name: 'write_article_tool', arguments: ask });
      assert.equal(elsewhere.isError, true);
      assert.match(elsewhere.content[0].text, /HTTP 404/);
    });
    await t.test('submission tools save a profile, prepare a draft and withdraw it', async () => {
      const selected = { projectId: project.id };
      const destinationId = 'directory:transport-fixture';
      assert.equal((await client.callTool({ name: 'get_product_profile', arguments: selected })).isError, true);
      const profile = await call('save_product_profile', { ...selected, name: 'Transport evidence', kind: 'saas',
        summary: 'Tracks research evidence for a team.', description: 'A hosted research tracker.',
        websiteUrl: 'https://example.org', pricing: 'freemium', openSource: false, categories: ['research'] });
      assert.equal(profile.revision, 1);
      assert.equal((await call('get_product_profile', selected)).name, 'Transport evidence');
      const found = await call('search_destinations', { query: 'transport', kind: 'directory', limit: 5 });
      assert.deepEqual(found.map((item) => item.id), [destinationId]);
      assert.equal((await call('get_destination', { destinationId })).playbook.form.url, 'https://directory.example.com/submit');
      const ranked = await call('recommend_destinations', selected);
      assert.ok(ranked.some((item) => item.destination.id === destinationId && item.reasons.some((reason) => reason.includes('research'))));
      const draft = await call('prepare_submission', { ...selected, destinationId, requestKey: 'transport-form' });
      assert.equal(draft.change.form.url, 'https://directory.example.com/submit');
      assert.equal((await call('prepare_submission', { ...selected, destinationId, requestKey: 'transport-form' })).id, draft.id);
      const item = { ...selected, submissionId: draft.id };
      assert.equal((await call('update_submission_draft', { ...item, section: 'Research' })).section, 'Research');
      assert.equal((await call('refresh_submission', item)).state, 'draft');
      assert.equal((await call('get_submission', item)).events.length, 3);
      assert.deepEqual((await call('list_submissions', { ...selected, state: 'draft' })).map((row) => row.id), [draft.id]);
      assert.equal((await call('get_submission_summary', selected)).prepared, 1);
      assert.deepEqual((await call('get_submission_report', selected)).map((line) => [line.submissionId, line.state]), [[draft.id, 'draft']]);
      assert.equal((await call('withdraw_submission', item)).state, 'withdrawn');
      const again = await call('prepare_submission', { ...selected, destinationId });
      assert.equal((await call('skip_submission', { ...selected, submissionId: again.id })).state, 'skipped');
      const approvable = await call('prepare_submission', { ...selected, destinationId });
      const sending = { ...selected, submissionId: approvable.id };
      assert.equal((await call('approve_submission', { ...sending, contentHash: approvable.contentHash })).state, 'approved');
      const handoff = await call('get_submission_handoff', sending);
      assert.equal(handoff.manualLink, 'https://directory.example.com/submit');
      assert.match(handoff.steps.at(-1), /record_submission_result/);
      const sent = await call('record_submission_result', { ...sending, url: 'https://forms.example.org/thanks/transport-evidence' });
      assert.equal(sent.state, 'sent');
      assert.equal(sent.route, 'agent');
      const formCheck = await client.callTool({ name: 'check_submission', arguments: sending });
      assert.equal(formCheck.isError, true);
      assert.match(formCheck.content[0].text, /HTTP 409/);
      const early = await client.callTool({ name: 'list_submission_replacements', arguments: sending });
      assert.equal(early.isError, true);
      assert.match(early.content[0].text, /HTTP 409/);
      assert.deepEqual(await call('get_github_connection', {}),
        { connected: false, login: null, connectedAt: null, storageAvailable: true });
      assert.equal((await call('disconnect_github', {})).connected, false);
      assert.equal((await otherClient.callTool({ name: 'get_submission', arguments: item })).isError, true);
    });
  },
);
