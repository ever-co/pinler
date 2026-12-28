// SPDX-License-Identifier: Apache-2.0
// The agency reports of the stand-in server. Harbor Cafe makes one over the counts of three clients. A shared page sends
// no cookie, so its token finds the state it was made in.
import type {
  AgencyCoverage,
  AgencyProjectApproval,
  AgencyReport,
  AgencySource,
  Coverage,
} from '@ever-pinler/runtime-api-client/api';
import type { Project } from '@ever-pinler/runtime-api-client';
import { type Found, now, problem } from './research-state.ts';

interface Approval extends AgencyProjectApproval {
  project: string;
  coverage: Coverage;
}

export interface AgencyState {
  made: number;
  /** The reports of a project. */
  reports: Record<string, AgencyReport[]>;
  approvals: Approval[];
  /** The code of a report that works now, by report. */
  codes: Record<string, string>;
  /** The link of a report that works now, by report, with the approvals it shows. */
  links: Record<string, { token: string; shows: string[] }>;
}

const reportId = 'a9e6c100-0000-4000-8000-000000000001';
const approvalId = (place: number) => `a9e6c200-0000-4000-8000-${String(place).padStart(12, '0')}`;
const opened = new Map<string, AgencyState>();
const unavailable = 'Agency report is unavailable.';
const day = 24 * 3600 * 1000;

const counts = (competing: number, cited: number, others: number, missing: number): Coverage => ({
  'competing-no-owned': competing,
  'owned-cited': cited,
  'other-sources': others,
  'empty-list': 2,
  'partial-list': 3,
  'missing-list': missing,
  unattributed: 0,
  'no-answer': 1,
});

export function agencyAtStart(): AgencyState {
  const clients = [
    ['North region', counts(14, 38, 9, 4)],
    ['South region', counts(31, 12, 6, 7)],
    ['Online store', counts(8, 21, 17, 0)],
  ] as const;
  const approvals = clients.map(([label, coverage], place) => ({
    approvalId: approvalId(place + 1),
    label,
    dataset: 'answer-citation-evidence' as const,
    approvedAt: now,
    reportId,
    reportTitle: 'Quarterly visibility',
    project: `client-${place + 1}`,
    coverage,
  }));
  const report = { id: reportId, title: 'Quarterly visibility', createdAt: now, inviteExpiresAt: null, shareExpiresAt: null };
  return { made: 0, reports: { 'harbor-cafe': [report] }, approvals, codes: {}, links: {} };
}

const ok = (value: unknown, status = 200): Found => ({ status, value });
const missing = (message: string) => problem(404, 'not_found', message);
const after = (time: number) => new Date(Date.parse(now) + time).toISOString();

function pageOf<Item>(items: readonly Item[], url: URL): Item[] {
  const offset = Number(url.searchParams.get('offset') ?? 0);
  return items.slice(offset, offset + Number(url.searchParams.get('limit') ?? 20));
}

function coverageOf(title: string, approvals: readonly Approval[], url: URL): AgencyCoverage {
  const total = counts(0, 0, 0, 0);
  for (const bucket of Object.keys(total) as (keyof Coverage)[]) {
    total[bucket] = approvals.reduce((sum, one) => sum + one.coverage[bucket], 0);
  }
  const sources = approvals.toSorted((one, other) => one.label.localeCompare(other.label)).map(({ label, coverage }) => ({ label, coverage }));
  return {
    version: 1,
    title,
    dataset: 'answer-citation-evidence',
    totalSources: approvals.length,
    limit: Number(url.searchParams.get('limit') ?? 20),
    offset: Number(url.searchParams.get('offset') ?? 0),
    coverage: total,
    sources: pageOf(sources, url),
  };
}

const sharedPath = /^\/api\/v1\/shared\/agency-reports\/([^/]+)$/;
export const isSharedAgencyAddress = (path: string) => sharedPath.test(path);

/** The report a shared link opens. A link that is wrong, ended or replaced reads the same. */
export function answerSharedAgency(authorization: string | undefined, url: URL): Found {
  const id = sharedPath.exec(url.pathname)?.[1] ?? '';
  const token = /^Bearer (pshr_[A-Za-z0-9_-]{43})$/.exec(authorization ?? '')?.[1] ?? '';
  const state = opened.get(token);
  const link = state?.links[id];
  const report = Object.values(state?.reports ?? {}).flat().find((one) => one.id === id);
  if (!state || !report || link?.token !== token) return missing(unavailable);
  return ok(coverageOf(report.title, state.approvals.filter((one) => link.shows.includes(one.approvalId)), url));
}

const projectPath = /^\/api\/v1\/projects\/([^/]+)\/(agency-reports|agency-approvals|agency-invitations)(?:\/([^/]+))?(?:\/([^/]+))?$/;
export const isAgencyAddress = (path: string) => projectPath.test(path);

function answerReport(state: AgencyState, report: AgencyReport, part: string, method: string, url: URL, body: Record<string, unknown>): Found {
  const approvals = state.approvals.filter((one) => one.reportId === report.id);
  if (part === 'summary') return ok(coverageOf(report.title, approvals, url));
  if (part === 'sources') {
    const sources = approvals.map(({ approvalId: id, label, dataset, approvedAt }): AgencySource => ({ approvalId: id, label, dataset, approvedAt }));
    return ok(pageOf(sources, url));
  }
  state.made += 1;
  if (part === 'invitation') {
    delete state.codes[report.id];
    report.inviteExpiresAt = null;
    if (method === 'DELETE') return ok({ revoked: true });
    const token = `pinv_${`code${state.made}`.padEnd(43, 'x')}`;
    state.codes[report.id] = token;
    report.inviteExpiresAt = after(7 * day);
    return ok({ token, expiresAt: report.inviteExpiresAt }, 201);
  }
  delete state.links[report.id];
  report.shareExpiresAt = null;
  if (method === 'DELETE') return ok({ revoked: true });
  const shows = body.approvalIds as string[];
  if (shows.some((id) => !approvals.some((one) => one.approvalId === id))) {
    return problem(400, 'bad_request', 'Choose sources that are approved for this report.');
  }
  // The page of a link names no test, so its token is like no other in the whole stand-in.
  const token = `pshr_${`link${opened.size + 1}`.padEnd(43, 'x')}`;
  state.links[report.id] = { token, shows };
  opened.set(token, state);
  report.shareExpiresAt = after(Number(body.hours ?? 168) * 3600 * 1000);
  return ok({ token, expiresAt: report.shareExpiresAt, sources: shows.length }, 201);
}

function answerClient(state: AgencyState, project: Project, part: string, id: string | undefined, method: string, url: URL, body: Record<string, unknown>): Found {
  const given = state.approvals.filter((one) => one.project === project.id);
  if (part === 'agency-approvals' && method === 'GET') {
    return ok(pageOf(given, url).map(({ project: _, coverage: __, ...approval }) => approval));
  }
  if (part === 'agency-approvals' && method === 'DELETE') {
    if (!given.some((one) => one.approvalId === id)) return missing('Project approval was not found.');
    state.approvals = state.approvals.filter((one) => one.approvalId !== id);
    return ok({ revoked: true });
  }
  const report = Object.values(state.reports).flat().find((one) => state.codes[one.id] === body.token);
  if (!report) return missing('Source invitation is unavailable.');
  if (part === 'agency-invitations') {
    const { id: asked, title } = report;
    return ok({ id: asked, title, ownerDomain: 'harbor-cafe.example.com', dataset: 'answer-citation-evidence', expiresAt: report.inviteExpiresAt });
  }
  state.made += 1;
  const approval: Approval = {
    approvalId: approvalId(100 + state.made),
    label: String(body.label),
    dataset: 'answer-citation-evidence',
    approvedAt: now,
    reportId: report.id,
    reportTitle: report.title,
    project: project.id,
    coverage: counts(5, 11, 3, 1),
  };
  state.approvals.push(approval);
  return ok({ approvalId: approval.approvalId, label: approval.label, dataset: approval.dataset, approvedAt: now }, 201);
}

export function answerAgency(state: AgencyState, projects: readonly Project[], method: string, url: URL, sent: unknown): Found {
  const [, projectId = '', part = '', id, more] = projectPath.exec(url.pathname) ?? [];
  const body = (sent ?? {}) as Record<string, unknown>;
  const project = projects.find((one) => one.id === projectId);
  if (!project) return missing('Project was not found.');
  if (part !== 'agency-reports') return answerClient(state, project, part, id, method, url, body);
  const reports = state.reports[projectId] ?? [];
  if (id) {
    const report = reports.find((one) => one.id === id);
    return report ? answerReport(state, report, more ?? '', method, url, body) : missing('Agency report was not found.');
  }
  if (method === 'GET') return ok(pageOf(reports, url));
  state.made += 1;
  const made = { id: `a9e6c100-0000-4000-8000-${String(100 + state.made).padStart(12, '0')}`, title: String(body.title), createdAt: now, inviteExpiresAt: null, shareExpiresAt: null };
  state.reports[projectId] = [made, ...reports];
  return ok(made, 201);
}
