// SPDX-License-Identifier: Apache-2.0
// The rules and the inbox of the projects of the stand-in. Harbor Cafe starts with four alerts and no rule; a scene with
// many alerts fills its inbox past one page.
import type { Project } from '@ever-pinler/runtime-api-client';
import type { AlertRule, AlertSink, AlertTrigger, ResearchAlert } from '@ever-pinler/runtime-api-client/api';

export interface AlertsState {
  rules: AlertRule[];
  alerts: ResearchAlert[];
  /** How many rules and alerts were made, for their ids. */
  made: number;
}

interface Found {
  status: number;
  value: unknown;
}

const path = /^\/api\/v1\/projects\/([^/]+)\/(alert-sinks|alert-rules|alerts)(?:\/([^/]+)\/(state|read|retry))?$/;
const inbox: AlertSink = { id: 'inbox', name: 'Project inbox', external: false, version: 1, capability: 'receive-research-alert' };
const ofMentions: readonly AlertTrigger[] = ['mention-removed', 'mention-live', 'outreach-needs-you', 'pitch-drafted'];
const kinds: readonly AlertTrigger[] = ['clicks-fell', 'page-left-index', 'listing-removed', 'submissions-weekly'];
const ofRuns: readonly AlertTrigger[] = ['run-failed', 'rank-changed'];
const now = '2026-12-20T09:30:00.000Z';

export const isAlertsAddress = (pathname: string) => path.test(pathname);

const idOf = (count: number) => `00000000-0000-4000-8000-${count.toString(16).padStart(12, '0')}`;

function alertOf(project: string, count: number, trigger: AlertTrigger, observedAt: string, readAt: string | null): ResearchAlert {
  return {
    id: idOf(0xa1e000 + count),
    projectId: project,
    ruleId: idOf(0xa1e0),
    runId: null,
    baselineRunId: null,
    providerId: null,
    capability: null,
    scheduleId: null,
    trigger,
    sinkId: 'inbox',
    previousPosition: null,
    currentPosition: null,
    observedAt,
    createdAt: observedAt,
    readAt,
    delivery: 'delivered',
    attempts: 0,
    deliveredAt: observedAt,
  };
}

/** Four alerts of Harbor Cafe, newest first, the oldest read; with `many`, 23 more before them. */
export function createAlerts(projects: readonly Project[], many = false): AlertsState {
  const first = projects.find((project) => project.id === 'harbor-cafe');
  if (!first) return { rules: [], alerts: [], made: 0 };
  const alerts = [
    alertOf(first.id, 1, 'clicks-fell', '2026-12-19T06:10:00.000Z', null),
    alertOf(first.id, 2, 'listing-removed', '2026-12-18T14:02:00.000Z', null),
    alertOf(first.id, 3, 'page-left-index', '2026-12-17T06:05:00.000Z', null),
    alertOf(first.id, 4, 'submissions-weekly', '2026-12-14T08:00:00.000Z', '2026-12-14T09:12:00.000Z'),
  ];
  if (many) {
    for (let count = 5; count < 28; count += 1) {
      const day = String(13 - Math.floor((count - 5) / 2)).padStart(2, '0');
      alerts.push(alertOf(first.id, count, kinds[count % kinds.length] ?? 'clicks-fell', `2026-12-${day}T0${count % 10}:00:00.000Z`, '2026-12-14T09:12:00.000Z'));
    }
  }
  return { rules: [], alerts, made: 0 };
}

/** The same inbox with the week of the answers at its end, as the server words it. */
export function withTheWeek(state: AlertsState): AlertsState {
  const details = [
    '2026-12-07 to 2026-12-13: 330 answers.',
    'Visibility: 55% in 330 answers, 48% the week before (a clear change).',
    'Share of voice: 24% in 330 answers, 23% the week before (no clear change).',
    'Position: 1.8 in 181 answers, 1.9 the week before (no clear change).',
    'Tone: 74 of 100 in 181 answers, 80 of 100 the week before (a clear change).',
    'Visibility on made-up-app: 48%, 39% the week before.',
    '2 prompts began to lead to competitors only.',
  ];
  const week = { ...alertOf('harbor-cafe', 40, 'visibility-weekly', '2026-12-14T00:40:00.000Z', null), details };
  return { ...state, alerts: [...state.alerts, week] };
}

/** What the mentions of Harbor Cafe told, a day apart, newest first and all unread. */
export function createMentionAlerts(projects: readonly Project[]): AlertsState {
  const first = projects.find((project) => project.id === 'harbor-cafe');
  if (!first) return { rules: [], alerts: [], made: 0 };
  const alerts = ofMentions.map((kind, index) => alertOf(first.id, 40 + index, kind, `2026-12-${19 - index}T06:20:00.000Z`, null));
  return { rules: [], alerts, made: 0 };
}

/** What two runs of Harbor Cafe told, newest first and unread: a place that moved, and a scheduled check that failed. */
export function createRunAlerts(projects: readonly Project[]): AlertsState {
  const first = projects.find((project) => project.id === 'harbor-cafe');
  if (!first) return { rules: [], alerts: [], made: 0 };
  const run = { providerId: 'dataforseo', capability: 'rank', runId: idOf(0xa1f001) };
  const moved = { ...run, baselineRunId: idOf(0xa1f002), previousPosition: 7, currentPosition: 3 };
  const failed = { ...run, runId: idOf(0xa1f003), scheduleId: idOf(0xa1f004) };
  const alerts = [
    { ...alertOf(first.id, 60, 'rank-changed', '2026-12-19T06:20:00.000Z', null), ...moved },
    { ...alertOf(first.id, 61, 'run-failed', '2026-12-18T06:20:00.000Z', null), ...failed },
  ];
  return { rules: [], alerts, made: 0 };
}

const notFound = (message: string): Found => ({ status: 404, value: { status: 404, code: 'not_found', message } });

function readBody(body: unknown): { trigger?: unknown; sinkId?: unknown; enabled?: unknown } {
  return typeof body === 'object' && body !== null ? body : {};
}

function makeRule(state: AlertsState, project: string, body: unknown): Found {
  const { trigger, sinkId } = readBody(body);
  const known = [...kinds, ...ofMentions, ...ofRuns];
  const kind = known.find((one) => one === trigger);
  if (!kind) return { status: 400, value: { status: 400, code: 'invalid', message: 'trigger must be one of the following values: ' + known.join(', ') } };
  if (sinkId !== inbox.id) return { status: 400, value: { status: 400, code: 'bad_request', message: 'This alert sink is unavailable.' } };
  const same = state.rules.find((rule) => rule.projectId === project && rule.trigger === kind && rule.sinkId === sinkId);
  if (same) return { status: 200, value: same };
  state.made += 1;
  const rule: AlertRule = { id: idOf(0xb000 + state.made), projectId: project, trigger: kind, sinkId, enabled: true, createdAt: now };
  state.rules.unshift(rule);
  return { status: 200, value: rule };
}

function changeRule(state: AlertsState, project: string, id: string, body: unknown): Found {
  const rule = state.rules.find((one) => one.projectId === project && one.id === id);
  if (!rule) return notFound('Alert rule was not found.');
  rule.enabled = readBody(body).enabled === true;
  return { status: 200, value: rule };
}

function listAlerts(state: AlertsState, project: string, url: URL): Found {
  const limit = Number(url.searchParams.get('limit') ?? 25);
  const offset = Number(url.searchParams.get('offset') ?? 0);
  const own = state.alerts.filter((alert) => alert.projectId === project);
  return { status: 200, value: own.slice(offset, offset + limit) };
}

function changeAlert(state: AlertsState, project: string, id: string, action: string): Found {
  const alert = state.alerts.find((one) => one.projectId === project && one.id === id);
  if (!alert) return notFound('Alert was not found.');
  if (action === 'retry') {
    const message = 'Enable the rule and its granted external sink before retrying delivery.';
    return { status: 409, value: { status: 409, code: 'alert_not_sendable', message } };
  }
  alert.readAt ??= now;
  return { status: 200, value: { id: alert.id, readAt: alert.readAt } };
}

/** Answers a call of the module of alerts, as the server does for a project of the workspace. */
export function answerAlerts(state: AlertsState, projects: readonly string[], method: string, url: URL, body: unknown): Found {
  const [, project = '', part, id, action] = path.exec(url.pathname) ?? [];
  if (!projects.includes(project)) return notFound('Project was not found.');
  if (part === 'alert-sinks' && method === 'GET') return { status: 200, value: [inbox] };
  if (part === 'alert-rules' && !id && method === 'GET') return { status: 200, value: state.rules.filter((rule) => rule.projectId === project) };
  if (part === 'alert-rules' && !id && method === 'POST') return makeRule(state, project, body);
  if (part === 'alert-rules' && id && action === 'state' && method === 'POST') return changeRule(state, project, id, body);
  if (part === 'alerts' && !id && method === 'GET') return listAlerts(state, project, url);
  if (part === 'alerts' && id && action && method === 'POST') return changeAlert(state, project, id, action);
  return { status: 404, value: { status: 404, code: 'not_found', message: 'Unknown operation.' } };
}
