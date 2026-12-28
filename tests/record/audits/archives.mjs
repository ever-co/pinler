// SPDX-License-Identifier: Apache-2.0
// T1001: what the old functions make of stored audits. Each run is stored in the lane database, read back with the old
// selection (`auditEvidenceFields` of `audit-history.service.ts:19-24`, which turns the input into text the way
// PostgreSQL does), then given to `auditRecord`, `comparePage`, `compareCampaignAudits` and `campaignItem`.
import { archiveDomain, archivePairs, archiveRuns } from './rows.mjs';
import { demoWorld } from './demo.mjs';
import { idFor, insertProject, insertRun } from './old-app.mjs';
import { oldCampaignWorld, oldHistoryWorld, oldStructuredWorld, storeWorld, worldText } from './old-worlds.mjs';

const built = (name) => 'apps/api/dist/' + name + '.js';

export async function oldAuditFunctions(tools) {
  return {
    ...(await tools.old(built('audit-history'))),
    ...(await tools.old(built('audit-campaign'))),
    ...(await tools.old(built('audit-history.service'))),
    schema: await tools.old(built('schema')),
    database: await tools.old(built('database')),
  };
}

// The rows of one project as the old services select them, by id.
async function storedRows(session, old, projectId) {
  const db = session.app.get(old.database.ResearchDatabase).db;
  const rows = await db.select(old.auditEvidenceFields).from(old.schema.runs).where(old.projectAudits(projectId));
  return new Map(rows.map((row) => [row.id, row]));
}

function checkText(key, check) {
  return { key, ...check };
}

// A page as `auditRecord` keeps it, with its maps written as lists in their order.
function pageText(url, page) {
  const findings = [...page.findings].map(([key, finding]) => ({ key, title: finding.title, pageScoped: finding.pageScoped,
    evidence: [...finding.evidence], checks: [...finding.checks].map(([checkKey, check]) => checkText(checkKey, check)) }));
  return { url, inspected: page.inspected, attempted: page.attempted, discovered: page.discovered,
    checks: [...page.checks].map(([key, indexes]) => ({ key, evidence: indexes })), findings };
}

function recordText(record, withPages) {
  const pages = [...record.pages].map(([url, page]) => pageText(url, page));
  return withPages ? { summary: record.summary, pages } : { summary: record.summary };
}

// What the old comparison route answers for two records, without its refusals (`audit-history.service.ts:83-94`), and
// what the campaign counts make of the same two (`audit-campaign.ts:15-45`).
export function comparisonOf(old, baselineRow, currentRow, domain) {
  const baseline = old.auditRecord(baselineRow, domain);
  const current = old.auditRecord(currentRow, domain);
  const urls = [...new Set([...baseline.pages.keys(), ...current.pages.keys()])].sort();
  return {
    baseline: baseline.summary, current: current.summary, totalPages: urls.length,
    pages: urls.map((url) => old.comparePage(url, baseline.pages.get(url), current.pages.get(url))),
    campaign: old.compareCampaignAudits(baseline, current),
    item: old.campaignItem(currentRow, current, baseline),
    sameScope: old.hasMatchingAuditScope(baselineRow, currentRow, domain),
  };
}

function storedRun(run, id) {
  const stored = { id, ...run };
  if (run.inputText !== undefined) stored.input = JSON.parse(run.inputText);
  return stored;
}

function casesText(from, header, lines) {
  return '{\n"from": ' + JSON.stringify(from) + ',\n' + header + '"cases": [\n' + lines.join(',\n') + '\n]\n}\n';
}

async function handMade(tools, session, old) {
  const scope = 'archive';
  const project = { id: idFor(scope, 'project'), tenant: 'alpha', name: 'Hand-made archive', domain: archiveDomain };
  await insertProject(session.raw, project);
  const runs = archiveRuns();
  const ids = new Map(runs.map((run) => [run.name, idFor(scope, 'run ' + run.name)]));
  for (const run of runs) await insertRun(session.raw, { ...run, id: ids.get(run.name), projectId: project.id });
  const rows = await storedRows(session, old, project.id);
  const lines = runs.map((run) => {
    const id = ids.get(run.name);
    const output = recordText(old.auditRecord(rows.get(id), archiveDomain), true);
    return JSON.stringify({ input: [{ name: run.name, run: storedRun(run, id), domain: archiveDomain }], output });
  });
  const from = ['apps/api/src/audit-history.ts', 'apps/api/src/audit-history.service.ts:19-24'];
  tools.file('archives.json', casesText(from, '"project": ' + JSON.stringify(project) + ',\n', lines));
  const pairLines = archivePairs.map(([before, after]) => {
    const output = comparisonOf(old, rows.get(ids.get(before)), rows.get(ids.get(after)), archiveDomain);
    return JSON.stringify({ input: [{ name: before + ' then ' + after, baseline: ids.get(before), current: ids.get(after),
      domain: archiveDomain }], output });
  });
  tools.file('comparisons.json', casesText([...from, 'apps/api/src/audit-campaign.ts'],
    '"runs": "the ids are those of archives.json",\n', pairLines));
  return { archives: lines.length, comparisons: pairLines.length };
}

// The pairs a world compares: those it names, else each audit with the one before it in its project.
function pairsOf(world, text) {
  const byName = new Map(text.runs.map((run) => [run.name, run]));
  if (world.pairs) return world.pairs.map(([before, after]) => [byName.get(before), byName.get(after)]);
  const pairs = [];
  for (const project of world.projects) {
    const own = text.runs.filter((run) => run.projectId === project.id);
    for (let index = 1; index < own.length; index++) pairs.push([own[index - 1], own[index]]);
  }
  return pairs;
}

// A world of stored audits: every record of a page audit, and the comparisons of its pairs.
async function worldFile(tools, session, old, world, file) {
  const stored = await storeWorld(session, world, { insertProject, insertRun });
  const text = worldText(world, stored);
  const domains = new Map(world.projects.map((project) => [project.id, project.domain]));
  const rows = new Map();
  for (const project of world.projects) {
    for (const [id, row] of await storedRows(session, old, project.id)) rows.set(id, row);
  }
  const lines = [];
  const recorded = world.recorded ?? (() => true);
  for (const run of text.runs.filter((item) => rows.has(item.id) && recorded(item.name))) {
    const record = recordText(old.auditRecord(rows.get(run.id), domains.get(run.projectId)), true);
    lines.push(JSON.stringify({ input: [{ name: run.name, record: run.id }], output: record }));
  }
  const pairs = pairsOf(world, text).filter(([before, after]) => rows.has(before.id) && rows.has(after.id));
  for (const [before, after] of pairs) {
    const output = comparisonOf(old, rows.get(before.id), rows.get(after.id), domains.get(after.projectId));
    lines.push(JSON.stringify({ input: [{ name: before.name + ' then ' + after.name, baseline: before.id, current: after.id }],
      output }));
  }
  const header = '"projects": ' + JSON.stringify(text.projects) + ',\n"runs": [\n' +
    text.runs.map((run) => JSON.stringify(run)).join(',\n') + '\n],\n';
  tools.file(file, casesText([world.from, 'apps/api/src/audit-history.ts', 'apps/api/src/audit-campaign.ts'], header, lines));
  return { count: lines.length, stored };
}

// Writes the archives and returns, beside the counts, the ids of the stored worlds the route cases read again.
export async function archiveFiles(tools, session) {
  const old = await oldAuditFunctions(tools);
  const counts = await handMade(tools, session, old);
  const worlds = { demo: await demoWorld(tools), history: oldHistoryWorld(), campaign: oldCampaignWorld(),
    structured: await oldStructuredWorld(tools) };
  const files = { demo: 'archives-demo', history: 'archives-old-audit-history', campaign: 'archives-old-audit-campaign',
    structured: 'archives-old-structured-page' };
  const stored = {};
  for (const [key, world] of Object.entries(worlds)) {
    const result = await worldFile(tools, session, old, world, files[key] + '.json');
    counts[files[key]] = result.count;
    stored[key] = { world, ids: result.stored };
  }
  return { counts, stored };
}
