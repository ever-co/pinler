// SPDX-License-Identifier: Apache-2.0
import type { CsvRow } from '@ever-pinler/kit-ui';
import type { SocialAccount, SocialActivity, SocialNetwork, SocialPost, SocialReport } from '@ever-pinler/runtime-api-client/api';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';

export const periods = ['7', '14', '30', '60', '90'] as const;
export const rankings = ['latest', 'views', 'engagement', 'likes'] as const;
export type Ranking = (typeof rankings)[number];

export function dollars(micros: number, maximumFractionDigits = 2) {
  return inBrowserLanguage.number(micros / 1_000_000, { style: 'currency', currency: 'USD', maximumFractionDigits });
}

export function networkName(networks: SocialNetwork[], id: string) {
  return networks.find((one) => one.network === id)?.title ?? id;
}

export function accountName(networks: SocialNetwork[], account: SocialAccount) {
  return `${networkName(networks, account.network)} · ${account.handle}`;
}

export function month(networks: SocialNetwork[], id: string) {
  return (networks.find((one) => one.network === id)?.dailyMicros ?? 0) * 30;
}

export function estimated(report: SocialReport) {
  return report.accounts.reduce((sum, account) => account.paused ? sum : sum + month(report.networks, account.network), 0);
}

/** An unreported metric is always last, even if the lowest reported number is zero. */
export function ranked(posts: SocialPost[], by: Ranking) {
  if (by === 'latest') return posts;
  return posts.toSorted((a, b) => (b[by] ?? -1) - (a[by] ?? -1));
}

/** A measured day can have zero posts. A missing reading and a day outside the period are both unmeasured. */
export function calendar(from: string, to: string, activity: SocialActivity[], metric: 'posts' | 'replies') {
  const first = new Date(from);
  first.setUTCDate(first.getUTCDate() - (first.getUTCDay() + 6) % 7);
  const dayMillis = 86_400_000;
  const firstTime = first.getTime();
  const weeks: number[] = [];
  for (let week = firstTime; week <= Date.parse(to); week += 7 * dayMillis) weeks.push(week);
  const counts = new Map<string, number>();
  for (const day of activity) {
    const count = day[metric];
    if (count != null) counts.set(day.day, (counts.get(day.day) ?? 0) + count);
  }
  const weekdays = Array.from({ length: 7 }, (_, index) => index);
  const values = weekdays.map((index) => weeks.map((week) => {
    const day = new Date(week + index * dayMillis).toISOString().slice(0, 10);
    if (day < from || day > to) return null;
    return counts.get(day) ?? null;
  }));
  return {
    columns: weeks.map((week) => inBrowserLanguage.moment(week, { timeZone: 'UTC', day: 'numeric', month: 'numeric' })),
    rows: weekdays.map((index) => inBrowserLanguage.moment(firstTime + index * dayMillis, { timeZone: 'UTC', weekday: 'short' })),
    values,
  };
}

export function selectedRows(report: SocialReport, profileId?: string) {
  const keep = (row: { profileId: string }) => !profileId || row.profileId === profileId;
  return {
    accounts: report.accounts.filter((account) => !profileId || account.id === profileId),
    history: report.history.filter(keep),
    activity: report.activity.filter(keep),
    posts: report.posts.filter(keep),
  };
}
export type Rows = ReturnType<typeof selectedRows>;

export function accountRows(data: Rows): CsvRow[] {
  return [
    ['profileId', 'network', 'handle', 'url', 'name', 'competitor', 'lastSuccess', 'followers', 'growth', 'posts', 'replies', 'views', 'likes', 'comments', 'shares', 'engagementPercent', 'viewsPerPost'],
    ...data.accounts.map(({ id, network, handle, url, name, competitor, lastSuccess, metrics: m }) =>
      [id, network, handle, url, name, competitor, lastSuccess, m.followers, m.growth, m.posts, m.replies, m.views, m.likes, m.comments, m.shares, m.engagement, m.viewsPerPost]),
  ];
}

export function historyRows(data: Rows): CsvRow[] {
  const daily = new Map<string, SocialActivity & { followers?: number | null }>();
  for (const item of [...data.history, ...data.activity]) {
    const key = `${item.profileId}:${item.day}`;
    daily.set(key, { ...daily.get(key), ...item });
  }
  return [
    ['profileId', 'day', 'followers', 'posts', 'replies'],
    ...Array.from(daily.values(), ({ profileId, day, followers, posts, replies }) => [profileId, day, followers, posts, replies]),
  ];
}

export function postRows(data: Rows): CsvRow[] {
  return [
    ['profileId', 'postId', 'published', 'url', 'text', 'views', 'likes', 'comments', 'shares', 'engagementPercent'],
    ...data.posts.map((entry) => [entry.profileId, entry.id, entry.published, entry.url, entry.text, entry.views, entry.likes, entry.comments, entry.shares, entry.engagement]),
  ];
}
