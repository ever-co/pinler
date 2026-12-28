// SPDX-License-Identifier: Apache-2.0
// What answers said about Harbor Cafe in the first two months of 2025, counted for two windows of days as the server
// counts them: one question asked with every setting recorded, the same one without its model, and ten more.
import type {
  AnswerCohortEvidence,
  AnswerCohortGroup,
  AnswerCohortMetric,
  AnswerCohortReport,
  AnswerCohortStats,
} from '@ever-pinler/runtime-api-client/api';
import { type Found, idOf, problem } from './research-state.ts';

const path = /^\/api\/v1\/projects\/[^/]+\/answer-cohorts$/;

export const isCohortsAddress = (pathname: string) => path.test(pathname);

interface Sample {
  id: number;
  day: string;
  prompt: string;
  model: string | null;
  /** Nothing when the engine gave no answer. */
  mentioned: boolean | null;
  /** Nothing when the answer came without the list of its sources. */
  cited: boolean | null;
}

const breakfast = 'Where can I get breakfast near the harbor?';
const others = ['espresso', 'flat white', 'pastries', 'lunch', 'a quiet table', 'oat milk', 'a birthday cake', 'free Wi-Fi', 'a view of the boats', 'tea'];

const samples: readonly Sample[] = [
  ...['03', '04', '05', '06', '07', '08'].map((day, place) => ({
    id: 0x7a01 + place,
    day: `2025-01-${day}`,
    prompt: breakfast,
    model: 'Reader 1',
    mentioned: false,
    cited: false,
  })),
  { id: 0x7a11, day: '2025-02-03', prompt: breakfast, model: 'Reader 1', mentioned: true, cited: true },
  { id: 0x7a12, day: '2025-02-05', prompt: breakfast, model: 'Reader 1', mentioned: true, cited: null },
  { id: 0x7a21, day: '2025-01-04', prompt: breakfast, model: null, mentioned: false, cited: null },
  { id: 0x7a22, day: '2025-02-04', prompt: breakfast, model: null, mentioned: false, cited: null },
  ...others.map((wish, place) => ({
    id: 0x7a31 + place,
    day: '2025-01-10',
    prompt: `Which cafe near the harbor has ${wish}?`,
    model: 'Reader 1',
    mentioned: place % 3 === 0 ? null : place % 3 === 1,
    cited: null,
  })),
];

/** The run of the first sample, which a link of the evidence opens. */
export const firstSample = idOf(0x7a01);

const count = (values: readonly (boolean | null)[]): AnswerCohortMetric => ({
  positive: values.filter((value) => value === true).length,
  known: values.filter((value) => value !== null).length,
  unknown: values.filter((value) => value === null).length,
});

const evidenceOf = (sample: Sample): AnswerCohortEvidence => ({
  runId: idOf(sample.id),
  observedAt: `${sample.day}T12:00:00.000Z`,
  dateSource: 'captured',
  state: sample.mentioned === null ? 'no-answer' : 'returned',
});

function statsOf(found: readonly Sample[], evidence: { limit: number; offset: number }): AnswerCohortStats {
  const newest = found.toSorted((one, other) => other.day.localeCompare(one.day));
  const returned = newest.filter((sample) => sample.mentioned !== null);
  const at = (sample?: Sample) => (sample ? `${sample.day}T12:00:00.000Z` : null);
  return {
    samples: newest.length,
    returned: returned.length,
    noAnswer: newest.length - returned.length,
    mention: count(returned.map((sample) => sample.mentioned)),
    citation: count(returned.map((sample) => sample.cited)),
    firstSampleAt: at(newest.at(-1)),
    lastSampleAt: at(newest[0]),
    evidence: newest.slice(evidence.offset, evidence.offset + evidence.limit).map(evidenceOf),
  };
}

function changeOf(baseline: AnswerCohortMetric, current: AnswerCohortMetric): number | null {
  if (baseline.known === 0 || current.known === 0) return null;
  return (current.positive / current.known - baseline.positive / baseline.known) * 100;
}

function standingOf(model: string | null, baseline: AnswerCohortStats, current: AnswerCohortStats): AnswerCohortGroup['comparison']['status'] {
  if (model === null) return 'unknown-context';
  if (current.samples === 0) return 'baseline-only';
  return baseline.samples === 0 ? 'current-only' : 'comparable';
}

function groupOf(baseline: AnswerCohortStats, current: AnswerCohortStats, { prompt, model }: Sample): AnswerCohortGroup {
  const status = standingOf(model, baseline, current);
  const isComparable = status === 'comparable';
  return {
    providerId: 'made-up-answers',
    series: `made-up-answers:answers:${JSON.stringify({ prompt })}`,
    prompt,
    engine: 'Recorded assistant',
    method: 'search-surface',
    model,
    market: 'US',
    language: 'en',
    baseline,
    current,
    comparison: {
      status,
      mentionDeltaPp: isComparable ? changeOf(baseline.mention, current.mention) : null,
      citationDeltaPp: isComparable ? changeOf(baseline.citation, current.citation) : null,
    },
  };
}

/** Answers with the samples of Harbor Cafe in both windows. Every other project has none. */
export function answerCohorts(project: string, url: URL): Found {
  const asked = (name: string) => url.searchParams.get(name) ?? '';
  const number = (name: string, usual: number) => Number(url.searchParams.get(name) ?? usual);
  const [baselineFrom, baselineTo] = [asked('baselineFrom'), asked('baselineTo')];
  const [currentFrom, currentTo] = [asked('currentFrom'), asked('currentTo')];
  if (baselineTo >= currentFrom) return problem(400, 'bad_request', 'The baseline window must end before the current window starts.');
  const ours = project === 'harbor-cafe' ? samples : [];
  const between = (list: readonly Sample[], from: string, to: string) => list.filter(({ day }) => day >= from && day <= to);
  const evidence = { limit: number('evidenceLimit', 5), offset: number('evidenceOffset', 0) };
  const [baseline, current] = [between(ours, baselineFrom, baselineTo), between(ours, currentFrom, currentTo)];
  const sameQuestion = (one: Sample) => (other: Sample) => one.prompt === other.prompt && one.model === other.model;
  const firsts = [...baseline, ...current].filter((one, place, all) => all.findIndex(sameQuestion(one)) === place);
  const groups = firsts.map((one) =>
    groupOf(statsOf(baseline.filter(sameQuestion(one)), evidence), statsOf(current.filter(sameQuestion(one)), evidence), one),
  );
  const [limit, offset] = [number('limit', 50), number('offset', 0)];
  const value: AnswerCohortReport = {
    projectId: project,
    baseline: { from: baselineFrom, to: baselineTo, ...statsOf(baseline, { limit: 0, offset: 0 }) },
    current: { from: currentFrom, to: currentTo, ...statsOf(current, { limit: 0, offset: 0 }) },
    totalGroups: groups.length,
    comparableGroups: groups.filter(({ comparison }) => comparison.status === 'comparable').length,
    limit,
    offset,
    evidenceLimit: evidence.limit,
    evidenceOffset: evidence.offset,
    groups: groups.slice(offset, offset + limit),
  };
  return { status: 200, value };
}
