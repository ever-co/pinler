// SPDX-License-Identifier: Apache-2.0
// The reports of the stand-in server: topic gaps, and one an operator added that groups by question and engine. The
// answers of Harbor Cafe cite others for two questions, and 24 answers lack a list of sources; the other projects have
// no answer yet.
import type { Coverage, Definition, Evidence, GroupView, ProjectReport, ReportList } from '@ever-pinler/runtime-api-client/api';
import { runIds } from './research.ts';
import { type Found, now, problem } from './research-state.ts';

const path = /^\/api\/v1\/projects\/([^/]+)\/reports(?:\/([^/]+))?$/;

export const isReportAddress = (pathname: string) => path.test(pathname);

const nothing: Coverage = {
  'competing-no-owned': 0,
  'owned-cited': 0,
  'other-sources': 0,
  'empty-list': 0,
  'partial-list': 0,
  'missing-list': 0,
  unattributed: 0,
  'no-answer': 0,
};

const topicGaps: Definition = {
  version: 1,
  id: 'answer-topic-gaps',
  title: 'Answer topic gaps',
  description: 'Questions whose answers cite a competitor and leave the project out.',
  capability: 'answer-citation-evidence',
  include: ['competing-no-owned'],
  groupBy: 'question',
};

const availability: Definition = {
  version: 1,
  id: 'source-availability',
  title: 'Source availability',
  description: 'Inspect observed questions that returned missing or partially supplied sources, grouped by engine.',
  capability: 'answer-citation-evidence',
  include: ['missing-list', 'partial-list'],
  groupBy: 'question-engine',
};

const evidence = (made: Partial<Evidence>): Evidence => ({
  runId: runIds.answers,
  providerId: 'made-up-answers',
  recordedAt: now,
  answerIndex: 0,
  coverageIndex: null,
  citationIndex: null,
  citationHost: null,
  engine: 'Made-up assistant',
  bucket: 'competing-no-owned',
  ...made,
});

/** The samples behind a question. The first cites a competitor and says how complete its list of sources is. */
const breakfast = [
  evidence({ citationIndex: 1, coverageIndex: 3, citationHost: 'pier-kitchen.example.com' }),
  evidence({ engine: 'Another assistant', citationIndex: 1, citationHost: 'morning-table.example.com' }),
  evidence({ engine: null }),
  evidence({ citationIndex: 2, citationHost: 'pier-kitchen.example.com' }),
  evidence({ engine: 'Another assistant' }),
  evidence({}),
];

const dishes = ['bagel', 'brioche', 'bun', 'cake', 'cookie', 'crepe', 'croissant', 'muffin', 'omelette', 'pancake', 'porridge', 'waffle'];
const engines = ['Another assistant', 'Made-up assistant'];

/** One answer for each dish and engine: more groups than one page shows. */
const withoutSources = dishes.flatMap((dish, place) =>
  engines.map((engine, at) => ({
    key: `${place * 2 + at}`.padStart(64, '0'),
    question: `Who has the best ${dish} near the harbor?`,
    engine,
    evidence: [evidence({ engine, bucket: 'missing-list' })],
  })),
);

const questions = [
  { key: 'a'.repeat(64), question: 'Where can I get breakfast near the harbor?', engine: null, evidence: breakfast },
  { key: 'b'.repeat(64), question: 'Which cafe has a sea view?', engine: null, evidence: [evidence({})] },
];

const numberOf = (url: URL, name: string, usual: number) => Number(url.searchParams.get(name) ?? usual);

function groupsOf(groups: readonly Omit<GroupView, 'samples'>[], url: URL): GroupView[] {
  const asked = url.searchParams.get('group');
  const start = numberOf(url, 'evidenceOffset', 0);
  const end = start + numberOf(url, 'evidenceLimit', 3);
  const from = numberOf(url, 'offset', 0);
  const found = groups.filter(({ key }) => !asked || key === asked).slice(from, from + numberOf(url, 'limit', 20));
  return found.map((one) => ({ ...one, samples: one.evidence.length, evidence: one.evidence.slice(start, end) }));
}

export function answerReport(url: URL): Found {
  const [, project, report] = path.exec(url.pathname) ?? [];
  if (!report) {
    const list: ReportList = { reports: [topicGaps, availability], total: 2, limit: numberOf(url, 'limit', 20), offset: 0 };
    return { status: 200, value: numberOf(url, 'offset', 0) > 0 ? { ...list, reports: [] } : list };
  }
  const definition = [topicGaps, availability].find(({ id }) => id === report);
  if (!definition) return problem(404, 'not_found', 'Report was not found.');
  const isMeasured = project === 'harbor-cafe';
  const groups = definition === topicGaps ? questions : withoutSources;
  const value: ProjectReport = {
    projectId: project ?? '',
    definition,
    coverage: isMeasured ? { ...nothing, 'competing-no-owned': 7, 'owned-cited': 9, 'missing-list': 4, 'partial-list': 2 } : nothing,
    totalGroups: isMeasured ? groups.length : 0,
    limit: numberOf(url, 'limit', 20),
    offset: numberOf(url, 'offset', 0),
    evidenceLimit: numberOf(url, 'evidenceLimit', 3),
    evidenceOffset: numberOf(url, 'evidenceOffset', 0),
    groups: isMeasured ? groupsOf(groups, url) : [],
  };
  return { status: 200, value };
}
