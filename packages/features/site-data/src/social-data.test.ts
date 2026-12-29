// SPDX-License-Identifier: Apache-2.0
import type { SocialPost } from '@ever-pinler/runtime-api-client/api';
import { expect, test } from 'vitest';
import { calendar, historyRows, ranked } from './social-data.ts';

const friday = '2027-01-01';
const monday = '2027-01-04';

test('calendar joins accounts by UTC day and leaves partial weeks unmeasured across the year boundary', () => {
  const events = [
    { profileId: 'one', day: friday, posts: 3, replies: 1 },
    { profileId: 'two', day: friday, posts: 2, replies: 0 },
    { profileId: 'one', day: monday, posts: 0, replies: 2 },
  ];
  const grid = calendar('2026-12-31', monday, events, 'posts');
  expect(grid.values[4]).toEqual([5, null]);
  expect(grid.values[5]).toEqual([null, null]);
  expect(grid.values[0]).toEqual([null, 0]);
  expect(calendar('2026-12-31', monday, events, 'replies').values[0]).toEqual([null, 2]);
});

test('ranking preserves the newest order for ties, keeps missing views after zero and leaves the original order alone', () => {
  const entry = (id: string, views: number | null): SocialPost => ({
    id, profileId: 'one', views, likes: null, comments: null, shares: null, engagement: null,
    published: '2027-01-01T04:30:00Z', text: '', url: 'https://example.com/post',
  });
  const posts = [entry('a', null), entry('b', 0), entry('c', 72), entry('d', 72)];
  expect(ranked(posts, 'views').map((p) => p.id)).toEqual(['c', 'd', 'b', 'a']);
  expect(ranked(posts, 'latest').map((p) => p.id)).toEqual(['a', 'b', 'c', 'd']);
});

test('calendar separates unknown reply or post counts from measured zeroes on the same day', () => {
  const activity = [
    { profileId: 'one', day: friday, posts: 0, replies: null },
    { profileId: 'one', day: monday, posts: null, replies: 0 },
    { profileId: 'two', day: monday, replies: null },
  ];
  expect(calendar(friday, monday, activity, 'posts').values[4]).toEqual([0, null]);
  expect(calendar(friday, monday, activity, 'replies').values[4]).toEqual([null, null]);
  expect(calendar(friday, monday, activity, 'posts').values[0]).toEqual([null, null]);
  expect(calendar(friday, monday, activity, 'replies').values[0]).toEqual([null, 0]);
});

test('daily files pair followers and posting activity by account without discarding days where only posts are known', () => {
  expect(historyRows({
    accounts: [], posts: [],
    history: [{ profileId: 'one', day: friday, followers: 42 }, { profileId: 'two', day: friday, followers: 0 }],
    activity: [
      { profileId: 'two', day: friday, posts: 5, replies: 0 },
      { profileId: 'one', day: monday, posts: 1, replies: null },
      { profileId: 'two', day: monday, posts: null, replies: 3 },
    ],
  }).slice(1)).toEqual([
    ['one', friday, 42, undefined, undefined],
    ['two', friday, 0, 5, 0],
    ['one', monday, undefined, 1, null],
    ['two', monday, undefined, null, 3],
  ]);
});
