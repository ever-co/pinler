// SPDX-License-Identifier: Apache-2.0
// What the research of a stand-in project adds up to. Harbor Cafe was measured in answers, in results and in an index
// of links; the other projects count their runs and have nothing else.
import type { AnswerCoverage, Dashboard, OrganicRank, RankEvidence, SiteAuthority } from '@ever-pinler/runtime-api-client/api';
import { type Found, now, problem, type ResearchState } from './research-state.ts';

const dashboardPath = /^\/api\/v1\/projects\/[^/]+\/dashboard$/;
const day = 24 * 60 * 60 * 1000;

export const isDashboardAddress = (pathname: string) => dashboardPath.test(pathname);

const coverage: readonly AnswerCoverage[] = [
  { providerId: 'made-up-answers', engine: 'Made-up assistant', method: 'model-api', samples: 24, noAnswer: 0, mentionKnown: 24, mentioned: 15, citationKnown: 24, cited: 9 },
  { providerId: 'made-up-answers', engine: 'Made-up search', method: 'search-surface', samples: 18, noAnswer: 6, mentionKnown: 18, mentioned: 4, citationKnown: 0, cited: 0 },
  { providerId: 'made-up-index', engine: null, method: null, samples: 3, noAnswer: 0, mentionKnown: 0, mentioned: 0, citationKnown: 3, cited: 0 },
];

const sources: Dashboard['citationSources'] = [
  { host: 'guide.example.com', citations: 31 },
  { host: 'harbor-cafe.example.com', citations: 22 },
  { host: 'pier-kitchen.example.com', citations: 12 },
  { host: 'reviews.example.com', citations: 5 },
];

type Standing = Pick<RankEvidence, 'status'> & { keyword: string; position?: number; best?: number; returned?: number; days: number };

/** Each way a keyword can stand, as the server tells them apart. */
const standings: readonly Standing[] = [
  { keyword: 'harbor cafe', status: 'ranked', position: 1, best: 1, returned: 10, days: 1 },
  { keyword: 'breakfast near the harbor', status: 'ranked', position: 5, best: 3, returned: 10, days: 1 },
  { keyword: 'cafe with a sea view', status: 'outside-observed', returned: 8, days: 2 },
  { keyword: 'best flat white', status: 'found-without-position', returned: 10, days: 2 },
  { keyword: 'vegan breakfast harbor', status: 'partial-results', returned: 3, days: 3 },
  { keyword: 'cafe open on sunday', status: 'empty-results', returned: 0, days: 4 },
  { keyword: 'quiet cafe to work', status: 'unknown', days: 5 },
];

const before = (days: number) => new Date(Date.parse(now) - days * day).toISOString();

function rankOf({ keyword, status, position, best, returned, days }: Standing, index: number, runId: string): OrganicRank {
  return {
    providerId: 'made-up-index',
    series: 'a'.repeat(64),
    keyword,
    samples: 4,
    rankedSamples: best === undefined ? 0 : 4,
    bestPosition: best ?? null,
    latestPosition: position ?? null,
    latestEvidence: { runId, index, status, returned: returned ?? null, observedAt: before(days), dateSource: 'supplier' },
  };
}

function authorityOf(runId: string): SiteAuthority {
  const reading = { runId, providerId: 'made-up-index', rankScale: [0, 1000] };
  return {
    site: 'harbor-cafe.example.com',
    latest: { ...reading, measuredAt: before(6), rank: 412, referringDomains: 87 },
    previous: { ...reading, measuredAt: before(34), rank: 398, referringDomains: 91 },
    change: { rank: 14, referringDomains: -4 },
  };
}

/** Answers the figures of a project over the days asked for. */
export function answerDashboard(state: ResearchState, project: string, keywordRun: string, url: URL): Found {
  const days = Number(url.searchParams.get('days') ?? 30);
  if (!Number.isInteger(days) || days < 1 || days > 365) return problem(400, 'bad_request', 'Select a window between 1 and 365 days.');
  const since = before(days);
  const runs = state.runs.filter((run) => run.projectId === project && run.createdAt >= since);
  const actions = state.actions.filter((action) => action.projectId === project);
  const runsAs = (status: string) => runs.filter((run) => run.status === status).length;
  const actionsAs = (status: string) => actions.filter((action) => action.status === status).length;
  const isMeasured = state.runs.some((run) => run.projectId === project && run.id === keywordRun);
  const isIn = (one: Standing) => isMeasured && before(one.days) >= since;
  const value: Dashboard = {
    days,
    since,
    runCounts: { queued: runsAs('queued'), running: runsAs('running'), completed: runsAs('completed'), failed: runsAs('failed') },
    organicRanks: standings.filter(isIn).map((one, index) => rankOf(one, index, keywordRun)),
    answerCoverage: isMeasured ? [...coverage] : [],
    citationSources: isMeasured ? sources : [],
    recommendationCounts: {
      open: actionsAs('open'),
      in_progress: actionsAs('in_progress'),
      implemented: actionsAs('implemented'),
      verified: actionsAs('verified'),
      dismissed: actionsAs('dismissed'),
    },
    authority: isMeasured ? authorityOf(keywordRun) : null,
  };
  return { status: 200, value };
}
