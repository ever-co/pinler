// SPDX-License-Identifier: Apache-2.0
// T1031: who may call each of the 18 operations of audits and reports. The old API runs with sign-in (a mailbox
// stand-in of the old tests takes the mail) and with the demo on, so every kind of caller exists: people with a session
// in their own or a joined workspace, integration keys of both scopes, operator keys, demo role keys, a visitor without
// an account and a stranger who holds only a shared link. Each caller asks each operation on the project of its own
// workspace, after the project is set back to the same state, so the answers differ only by who asks.
import { createHash } from 'node:crypto';
import { firstMoment, idFor } from '../audits/old-app.mjs';
import { archiveRuns } from '../audits/rows.mjs';
import { Names } from './agency.mjs';
import { captureRuns } from './project-world.mjs';

export const authUrl = 'http://localhost:14427';
export const authSettings = (mailbox) => ({ PINLER_AUTH_URL: authUrl, PINLER_AUTH_SECRET: 'made-up-signing-secret-of-the-golden-files-027',
  PINLER_AUTH_SMTP_URL: mailbox.url, PINLER_AUTH_EMAIL_FROM: 'Pinler <local@example.test>', PINLER_DEMO: 'true',
  PINLER_DEMO_SECRET: 'made-up-demo-secret-of-the-golden-files-of-027' });
const digest = (code) => createHash('sha256').update(code).digest('hex');
const madeUpCode = (prefix, label) => prefix + createHash('sha256').update('g27 code ' + label).digest('base64url').slice(0, 43);

// The 18 operations, in the order each caller asks them: reads first, then the writes that keep the state, then those
// that change it.
function operations(t) {
  const base = '/v1/projects/' + t.projectId;
  const report = base + '/agency-reports/' + t.reportId;
  return [
    ['audit history', 'GET', base + '/audit-history'],
    ['audit comparison', 'GET', base + '/audit-history/' + t.baselineId + '/compare/' + t.currentId],
    ['audit campaign', 'GET', base + '/audit-campaign', 'anchorRunId=' + t.currentId],
    ['report list', 'GET', base + '/reports'],
    ['report', 'GET', base + '/reports/answer-topic-gaps'],
    ['agency report list', 'GET', base + '/agency-reports'],
    ['sources', 'GET', report + '/sources'],
    ['agency summary', 'GET', report + '/summary'],
    ['approvals', 'GET', base + '/agency-approvals'],
    ['shared link', 'GET', '/v1/shared/agency-reports/' + t.reportId],
    ['invitation preview', 'POST', base + '/agency-invitations/preview', undefined, { token: t.invite }],
    ['approve', 'POST', base + '/agency-approvals', undefined, { reportId: t.reportId, token: t.invite, label: 'Access',
      dataset: 'answer-citation-evidence' }],
    ['create', 'POST', base + '/agency-reports', undefined, { title: 'Made in the access test' }],
    ['invite', 'POST', report + '/invitation'],
    ['share', 'POST', report + '/share', undefined, { approvalIds: [t.approvalId] }],
    ['end the link', 'DELETE', report + '/share'],
    ['stop inviting', 'DELETE', report + '/invitation'],
    ['withdraw', 'DELETE', base + '/agency-approvals/' + t.approvalId],
  ];
}

// One project per workspace that callers act in, with two audits, one captured answer, an agency report with a live
// invitation, an approval of the project itself and a link.
function target(name, tenant) {
  return { name, tenant, projectId: idFor('access', 'project ' + name), reportId: idFor('access', 'report ' + name),
    approvalId: idFor('access', 'approval ' + name), baselineId: idFor('access', 'baseline ' + name),
    currentId: idFor('access', 'current ' + name), invite: madeUpCode('pinv_', 'invite ' + name), share: madeUpCode('pshr_', 'share ' + name) };
}

async function storeTarget(tools, session, item) {
  const raw = session.raw;
  await raw.query('insert into projects (id, tenant, name, domain, market, language, created_at) values ($1, $2, $3, $4, $5, $6, $7)',
    [item.projectId, item.tenant, 'Access ' + item.name, 'access.example', 'US', 'en', '2026-01-01T00:00:00Z']);
  const runs = archiveRuns();
  const audits = [['comparison baseline', item.baselineId, '2026-06-01T00:00:00Z'], ['comparison current', item.currentId, '2026-06-02T00:00:00Z']];
  const columns = 'id, project_id, provider_id, capability, input, series, status, observations, recommendations, created_at';
  for (const [name, id, createdAt] of audits) {
    const run = runs.find((row) => row.name === name);
    await raw.query('insert into research_runs (' + columns + ") values ($1, $2, 'page-audit', 'audit', $3::jsonb, $4, 'completed', $5::jsonb, " +
      "'[]'::jsonb, $6)", [id, item.projectId, JSON.stringify(run.input), run.series, JSON.stringify(run.observations), createdAt]);
  }
  const owner = { name: item.name, tenant: item.tenant, domain: 'access.example', market: 'US', language: 'en' };
  const input = { prompt: 'Which tent is lightest?', engine: 'Engine A', answer: 'This one.', comparisonDomains: 'rival.example',
    citations: ['https://shop.rival.example/a'] };
  const [answer] = await captureRuns(tools, [{ name: 'answer', project: item.name, input, createdAt: '2026-06-03T00:00:00Z' }], [owner]);
  await raw.query('insert into research_runs (' + columns + ") values ($1, $2, 'answer-evidence', 'answers', $3::jsonb, $4, 'completed', " +
    "$5::jsonb, '[]'::jsonb, $6)", [idFor('access', 'answer ' + item.name), item.projectId, JSON.stringify(input), answer.series,
    JSON.stringify(answer.observations), answer.createdAt]);
}

// Sets the project back: only its own agency report, a live invitation, the approval of the project itself and a link.
async function resetTarget(session, item) {
  const raw = session.raw;
  await raw.query('delete from agency_sources where report_id in (select id from agency_reports where owner_project_id = $1)', [item.projectId]);
  await raw.query('delete from agency_reports where owner_project_id = $1', [item.projectId]);
  await raw.query('insert into agency_reports (id, owner_tenant, owner_project_id, title, invite_hash, invite_expires_at, share_hash, ' +
    "share_expires_at, share_sources, created_at) values ($1, $2, $3, 'Access report', $4, $5, $6, $5, $7::jsonb, $8)",
  [item.reportId, item.tenant, item.projectId, digest(item.invite), '2026-07-01T00:00:00Z', digest(item.share),
    JSON.stringify([item.approvalId]), '2026-06-10T00:00:00Z']);
  await raw.query('insert into agency_sources (report_id, project_id, approval_id, approved_by_tenant, label, dataset, approved_at) ' +
    "values ($1, $2, $3, $4, 'Access', 'answer-citation-evidence', $5)", [item.reportId, item.projectId, item.approvalId, item.tenant,
    '2026-06-11T00:00:00Z']);
}

export { operations, target, storeTarget, resetTarget, firstMoment, Names };
