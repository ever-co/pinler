// SPDX-License-Identifier: Apache-2.0
import type { Project } from '@ever-pinler/runtime-api-client';
import type { SocialAccount, SocialAccountInput, SocialNetwork, SocialReport } from '@ever-pinler/runtime-api-client/api';

const networks: SocialNetwork[] = [
  { title: 'X', network: 'x', dailyMicros: 1_660 },
  { title: 'Instagram', network: 'instagram', dailyMicros: 1_880 },
  { title: 'TikTok', network: 'tiktok', dailyMicros: 3_760 },
  { title: 'YouTube', network: 'youtube', dailyMicros: 3_760 },
  { title: 'Facebook', network: 'facebook', dailyMicros: 3_760 },
  { title: 'LinkedIn', network: 'linkedin', dailyMicros: 8_000 },
];

function account(id: string, input: SocialAccountInput, followers?: number): SocialAccount {
  const metrics = {
    followers, growth: followers ? 22 : null, posts: followers ? 2 : null, replies: followers && input.network === 'x' ? 3 : null,
    views: followers ? 900 : null, likes: followers ? 24 : null, comments: followers ? 12 : null,
    shares: null, engagement: followers ? 1_800 / followers : null, viewsPerPost: followers ? 450 : null,
  };
  const prior = followers && !input.competitor ? followers - 22 : null;
  return {
    ...input, id, url: `https://example.com/${input.handle}`, name: null, paused: false, error: null,
    lastSuccess: followers ? '2026-12-20T04:30:00Z' : null, lastAttempt: null,
    metrics, previous: {
      ...metrics, followers: followers ? followers - 22 : null, posts: prior ? 1 : null,
      views: prior ? 450 : null, likes: prior ? 12 : null, comments: prior ? 6 : null,
      viewsPerPost: prior ? 450 : null, engagement: prior ? 1_800 / prior : null,
    },
  };
}

export function createSocial() {
  const accounts: Record<string, SocialAccount[]> = {
    'harbor-cafe': [
      account('harbor', { network: 'x', handle: 'harborcafe' }, 900),
      account('hill', { network: 'instagram', handle: 'hillcoffee', competitor: 'Hill Coffee' }, 662),
    ],
  };
  return { accounts, cents: 100 };
}

function report(project: Project, accounts: SocialAccount[], url: URL, cents: number): SocialReport {
  const network = url.searchParams.get('network');
  const chosen = accounts.filter((one) => !network || one.network === network);
  const own = chosen.filter((one) => !one.competitor);
  const days = Number(url.searchParams.get('days') || 30);
  const from = new Date(Date.UTC(2026, 11, 21 - days)).toISOString().slice(0, 10);
  const known = chosen.filter((one) => one.lastSuccess);
  const recent = ['2026-12-20', '2026-12-19'];
  const seen = Array.from({ length: days }, (_, i) => new Date(Date.UTC(2026, 11, 20 - i)).toISOString().slice(0, 10));
  return {
    accounts: chosen, networks, dailyLimitMicros: cents * 10_000, from, to: '2026-12-20',
    connected: project.id === 'harbor-cafe', canManage: true, reservedMicros: 0, halted: false,
    brands: chosen.map(({ competitor, metrics, previous }) => ({ label: competitor ?? project.name, competitor, metrics, previous })),
    platforms: own.map(({ network: label, metrics, previous }) => ({ label, metrics, previous, competitor: null })),
    history: known.flatMap((row) => seen.map((day, index) => ({
      day, profileId: row.id, followers: (row.metrics.followers ?? 0) - Math.round(index * 22 / (days - 1)),
    }))),
    posts: recent.flatMap((day, index) => known.map((row) => ({
      id: day, url: `https://example.com/${row.id}/${day}`, text: index ? 'Winter coffee tasting' : 'Today at the cafe',
      profileId: row.id, published: `${day}T08:13:00Z`, views: index ? 700 : 200, likes: 12, shares: null, comments: 6,
      engagement: row.metrics.engagement,
    }))),
    activity: known.flatMap((row) => seen.map((day, index) => ({
      day, profileId: row.id, posts: index < recent.length ? 1 : 0,
      replies: row.metrics.replies == null ? null : index ? 0 : row.metrics.replies,
    }))),
  };
}

export function answerSocial(state: ReturnType<typeof createSocial>, project: Project, method: string, part: string, url: URL, body: unknown) {
  const accounts = state.accounts[project.id] ??= [];
  if (method === 'GET') return { status: 200, value: report(project, accounts, url, state.cents) };
  if (part === 'social/refresh-due') return { status: 200, value: { queued: accounts.filter((a) => !a.lastSuccess).length } };
  if (part === 'social/budget') {
    state.cents = (body as { dailyCents: number }).dailyCents;
    return { status: 200, value: { dailyLimitMicros: state.cents * 10_000 } };
  }
  if (part === 'social/discover') {
    return { status: 200, value: { links: [
      { network: 'youtube', handle: 'harborvideos', url: 'https://example.com/harborvideos' },
      { network: 'tiktok', handle: 'harborclips', url: 'https://example.com/harborclips' },
    ] } };
  }
  const [, id, action] = part.split('/');
  const profileId = id ?? crypto.randomUUID();
  if (action === 'remove') state.accounts[project.id] = accounts.filter((row) => row.id !== id);
  else if (!action) {
    const next = account(profileId, body as SocialAccountInput);
    state.accounts[project.id] = [...accounts.filter((row) => row.id !== profileId), next];
  }
  return { status: 200, value: { id: profileId } };
}
