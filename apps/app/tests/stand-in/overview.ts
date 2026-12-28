// SPDX-License-Identifier: Apache-2.0
// Made-up measurements of the projects of the stand-in, the same for the same project and period, with the days that
// were not measured and the zeros real data has.
import type { Project } from '@ever-pinler/runtime-api-client';
import type {
  OverviewDay,
  OverviewPositions,
  OverviewTotals,
  Portfolio,
  ProjectOverview,
} from '@ever-pinler/runtime-api-client/api';

const dayLength = 86_400_000;
/** The stand-in measures up to the day before this one, so captures stay the same. */
const today = Date.UTC(2026, 11, 20);
const periods = [7, 30, 90];
const timeZone = 'Europe/Sofia';

const dateOf = (time: number) => new Date(time).toISOString().slice(0, 10);

function numbers(seed: number) {
  let state = seed;
  return () => {
    state = (state * 1_103_515_245 + 12_345) % 2_147_483_648;
    return state / 2_147_483_648;
  };
}

function seedOf(text: string) {
  return [...text].reduce((sum, sign) => (sum * 31 + sign.charCodeAt(0)) % 2_147_483_647, 7);
}

/** The projects the stand-in starts with have measurements; one made during a test is new and has none yet. */
const measured = new Set(['harbor-cafe', 'green-bikes']);
const isNew = (project: Project) => !measured.has(project.id) && !onlyAnswers(project);
/** At such an address no search account is connected and no keyword is tracked, and the answers name many companies. */
const onlyAnswers = (project: Project) => project.domain.startsWith('answers-only.');

function daysOf(project: Project, count: number, endsBefore: number): OverviewDay[] {
  const next = numbers(seedOf(project.id) + endsBefore);
  const size = 1 + (seedOf(project.domain) % 5);
  const days: OverviewDay[] = [];
  for (let back = count; back >= 1; back -= 1) {
    const time = today - (endsBefore + back) * dayLength;
    const place = count - back;
    // Every thirteenth day the check did not run.
    if ((place + seedOf(project.id)) % 13 === 5) continue;
    const weekend = [0, 6].includes(new Date(time).getUTCDay()) ? 0.7 : 1;
    const clicks = Math.round((40 * size + place * 0.8 * size + next() * 30) * weekend);
    days.push({
      date: dateOf(time),
      clicks,
      impressions: clicks * 28 + Math.round(next() * 400),
      averagePosition: Math.round((16 - place * 0.06 - size + next() * 2) * 10) / 10,
      mentions: Math.max(0, Math.round(size * 2 + place * 0.1 + next() * 4 - 2)),
    });
  }
  return days;
}

function sum(days: readonly OverviewDay[], read: (day: OverviewDay) => number | null): number | null {
  if (days.length === 0) return null;
  return days.reduce((total, day) => total + (read(day) ?? 0), 0);
}

function totalsOf(days: readonly OverviewDay[]): OverviewTotals {
  const position = sum(days, (day) => day.averagePosition);
  return {
    clicks: sum(days, (day) => day.clicks),
    impressions: sum(days, (day) => day.impressions),
    averagePosition: position === null ? null : Math.round((position / days.length) * 10) / 10,
    mentions: sum(days, (day) => day.mentions),
  };
}

/** What is left of the days, or of their sums, where nobody reads search data. */
function withoutSearch<T extends OverviewTotals>(measurements: T): T {
  return { ...measurements, clicks: null, impressions: null, averagePosition: null };
}

function positionsOf(project: Project, days: readonly OverviewDay[]): OverviewPositions[] {
  const size = 1 + (seedOf(project.domain) % 5);
  return days.map((day, place) => {
    const grown = Math.floor((place * size) / 10);
    return { date: day.date, top3: 3 + grown, top10: 9 + size, top20: 14, top50: 18 - Math.min(8, grown), top100: 9, notFound: 12 };
  });
}

function answersOf(project: Project, mentions: number): ProjectOverview['answers'] {
  const others = [
    { name: 'Northwind', host: 'northwind.test', part: 0.6 },
    { name: 'Contoso', host: 'contoso.test', part: 0.45 },
    { name: 'Fabrikam', host: 'fabrikam.test', part: 0.2 },
    // A company followed by its name, without a site.
    { name: 'Tailspin Tours', host: null, part: 0.3 },
  ];
  const own = { name: project.name, host: project.domain, mentions, own: true };
  const rest = others.map(({ name, host, part }) => ({ name, host, mentions: Math.round(mentions * part), own: false }));
  return [own, ...rest].toSorted((one, other) => other.mentions - one.mentions);
}

const periodOf = (url: URL) => {
  const asked = Number(url.searchParams.get('days') ?? 30);
  return periods.includes(asked) ? asked : 30;
};

/** The overview of a project whose answers are collected and that has nothing else set up. */
function answersAlone(overview: ProjectOverview): ProjectOverview {
  const crowd = Array.from({ length: 5 }, (_, place) => ({
    name: `Company ${place + 1}`,
    host: `company-${place + 1}.test`,
    mentions: 5 - place,
    own: false,
  }));
  return {
    ...overview,
    days: overview.days.map(withoutSearch),
    now: withoutSearch(overview.now),
    before: withoutSearch(overview.before),
    beforeDays: overview.beforeDays.map(withoutSearch),
    positions: [],
    answers: [...(overview.answers ?? []), ...crowd].toSorted((one, other) => other.mentions - one.mentions),
  };
}

export function projectOverview(project: Project, url: URL): ProjectOverview {
  const count = periodOf(url);
  const from = dateOf(today - count * dayLength);
  const to = dateOf(today - dayLength);
  if (isNew(project)) {
    const nothing = totalsOf([]);
    return { from, to, timeZone, days: [], now: nothing, before: nothing, beforeDays: [], positions: [], answers: null };
  }
  const days = daysOf(project, count, 0);
  const beforeDays = daysOf(project, count, count);
  const now = totalsOf(days);
  const whole: ProjectOverview = {
    from,
    to,
    timeZone,
    days,
    now,
    before: totalsOf(beforeDays),
    beforeDays,
    positions: positionsOf(project, days),
    answers: answersOf(project, now.mentions ?? 0),
  };
  return onlyAnswers(project) ? answersAlone(whole) : whole;
}

export function portfolio(projects: readonly Project[], url: URL): Portfolio {
  const count = periodOf(url);
  return {
    from: dateOf(today - count * dayLength),
    to: dateOf(today - dayLength),
    timeZone,
    projects: projects.map((project) => {
      const overview = projectOverview(project, url);
      const last = overview.positions.at(-1);
      return {
        projectId: project.id,
        name: project.name,
        domain: project.domain,
        now: overview.now,
        before: overview.before,
        keywords: last ? last.top3 + last.top10 + last.top20 + last.top50 + last.top100 + last.notFound : null,
        firstPage: last ? last.top3 + last.top10 : null,
      };
    }),
  };
}

const projectPath = /^\/api\/v1\/projects\/([^/]+)\/overview$/;

export const isOverviewAddress = (path: string) => path === '/api/v1/portfolio' || projectPath.test(path);

/** The answer of an overview address, or undefined for any other address. */
export function answerOverview(projects: readonly Project[], url: URL): { status: number; value: unknown } | undefined {
  if (url.pathname === '/api/v1/portfolio') return { status: 200, value: portfolio(projects, url) };
  const [, id] = projectPath.exec(url.pathname) ?? [];
  if (id === undefined) return undefined;
  const project = projects.find((one) => one.id === id);
  if (!project) return { status: 404, value: { message: 'There is no such project here.' } };
  return { status: 200, value: projectOverview(project, url) };
}
