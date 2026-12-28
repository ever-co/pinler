// SPDX-License-Identifier: Apache-2.0
// Made-up measurements for the kit, the same on every load, with the gaps and the zeros real data has.
import { type DayMark, daysOf, type PositionCounts, type Value } from '@ever-pinler/kit-charts';

/** The same numbers on every load, so captures can be compared. */
function numbers(seed: number) {
  let state = seed;
  return () => {
    state = (state * 1_103_515_245 + 12_345) % 2_147_483_648;
    return state / 2_147_483_648;
  };
}

export const days = daysOf({ from: '2026-11-20', to: '2026-12-19' });
export const previousDays = daysOf({ from: '2026-10-21', to: '2026-11-19' });

const missing = new Set([9, 10, 22]);

function walk(seed: number, start: number, rise: number, spread: number): Value[] {
  const next = numbers(seed);
  return days.map((_day, place) => {
    if (missing.has(place)) return null;
    const weekend = place % 7 === 1 || place % 7 === 2 ? 0.72 : 1;
    return Math.round((start + rise * place + (next() - 0.5) * spread) * weekend);
  });
}

export const clicks = walk(7, 182, 3.1, 60);
export const clicksBefore = walk(11, 160, 1.2, 50).map((value, place) => (place === 9 || place === 10 || place === 22 ? 150 + place : value));
export const impressions = walk(5, 5200, 61, 900);
export const answerMentions = walk(3, 12, 0.35, 6);
export const competitorMentions = walk(13, 18, 0.05, 6);
export const secondCompetitor = walk(17, 9, 0.12, 5);
export const signUps = walk(19, 4, 0.2, 5);

/** What happened on single days: three at once, two beside each other, and a note. */
export const dayMarks: DayMark[] = [
  { id: 'letter-1', day: '2026-11-24', words: 'Letter 12 went to 214 people' },
  { id: 'entry-1', day: '2026-12-02', words: 'Entry live on Example Directory' },
  { id: 'entry-2', day: '2026-12-02', words: 'Entry live on Example Tools' },
  { id: 'mail-1', day: '2026-12-02', words: 'First e-mail of "Spring offer" sent' },
  { id: 'note-1', day: '2026-12-08', words: 'New prices on the site', kind: 'note' },
  { id: 'press-1', day: '2026-12-15', words: 'Named in Northwind News' },
  { id: 'entry-3', day: '2026-12-16', words: 'Entry live on Fabrikam List' },
];

const next = numbers(23);
export const averagePosition = days.map((_day, place) => (missing.has(place) ? null : Math.round((14 - place * 0.18 + next() * 3) * 10) / 10));

export const positionCounts: (PositionCounts | null)[] = days.map((_day, place) => {
  if (missing.has(place)) return null;
  const grown = Math.floor(place / 4);
  return { top3: 6 + grown, top10: 14 + (place % 3), top20: 19 - Math.floor(grown / 2), top50: 22, top100: 11, notFound: 18 - grown };
});

export const sources = [
  { id: 'organic', label: 'Search results', values: walk(31, 120, 2.4, 40) },
  { id: 'answers', label: 'Answer engines', values: walk(37, 16, 0.9, 10) },
  { id: 'social', label: 'Social', values: walk(41, 24, 0.1, 12) },
  { id: 'direct', label: 'Direct', values: walk(43, 30, 0.2, 10) },
];

export const pages = [
  { id: '1', label: '/guides/local-search-checklist', value: 1290, href: '#pages' },
  { id: '2', label: '/pricing', value: 864, href: '#pages' },
  { id: '3', label: '/blog/answer-engines-cite-sources', value: 702, href: '#pages' },
  { id: '4', label: '/features/rank-tracking', value: 455, href: '#pages' },
  { id: '5', label: '/', value: 318, href: '#pages' },
  { id: '6', label: '/blog/schema-for-small-shops', value: 241, href: '#pages' },
  { id: '7', label: '/docs/getting-started', value: 129, href: '#pages' },
  { id: '8', label: '/about', value: 88, href: '#pages' },
  { id: '9', label: '/blog/2025-roundup', value: 31, href: '#pages' },
  { id: '10', label: '/careers', value: 7, href: '#pages' },
];

export const voice = [
  { id: 'you', label: 'example.com', value: 412 },
  { id: 'first', label: 'northwind.test', value: 268 },
  { id: 'second', label: 'contoso.test', value: 191 },
  { id: 'third', label: 'fabrikam.test', value: 102 },
  { id: 'others', label: 'Everybody else', value: 154, rest: true },
];

export const weekdays = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
export const hours = Array.from({ length: 24 }, (_hour, hour) => String(hour).padStart(2, '0'));

const busy = numbers(47);
export const clicksByHour: Value[][] = weekdays.map((_day, row) =>
  hours.map((_hour, hour) => {
    if (row === 2 && hour >= 3 && hour <= 6) return null;
    const daytime = Math.max(0, Math.sin(((hour - 6) / 16) * Math.PI));
    const weekend = row >= 5 ? 0.45 : 1;
    const count = Math.round(daytime * 38 * weekend + busy() * 4 - 1);
    return Math.max(0, count);
  }),
);

const sum = (values: readonly Value[]) => values.reduce<number>((total, value) => total + (value ?? 0), 0);
export const totals = {
  clicks: sum(clicks),
  clicksBefore: sum(clicksBefore),
  impressions: sum(impressions),
  mentions: sum(answerMentions),
};
