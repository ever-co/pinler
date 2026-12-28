// SPDX-License-Identifier: Apache-2.0
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { endSession, keepInvitation, keptInvitation } from './index.ts';

const token = `${'A'.repeat(42)}_`;
const hour = 60 * 60 * 1000;
let kept: Map<string, string>;

beforeEach(() => {
  kept = new Map();
  vi.useFakeTimers({ now: new Date('2026-03-02T09:00:00Z') });
  vi.stubGlobal('window', {
    localStorage: {
      getItem: (name: string) => kept.get(name) ?? null,
      setItem: (name: string, value: string) => kept.set(name, value),
      removeItem: (name: string) => kept.delete(name),
    },
  });
});
afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

test('an invitation waits an hour for a sign-in and is gone from the browser then', () => {
  keepInvitation(token);
  vi.advanceTimersByTime(hour - 1);
  expect(keptInvitation()).toBe(token);
  vi.advanceTimersByTime(1);
  expect(keptInvitation()).toBeUndefined();
  expect(kept.size).toBe(0);
});

test.each([token, '{', 'null', '{"token":"short","until":9999999999999}', `{"token":"${token}"}`])(
  '%s, which this app did not keep, is no invitation',
  (found) => {
    kept.set('pinler.invitation', found);
    expect(keptInvitation()).toBeUndefined();
    expect(kept.size).toBe(0);
  },
);

test('signing out takes the invitation along, and a sign-out that failed leaves it', async () => {
  const answers = vi.fn<typeof fetch>();
  vi.stubGlobal('fetch', answers);
  keepInvitation(token);
  answers.mockResolvedValueOnce(new Response('{}', { status: 503 }));
  await expect(endSession()).rejects.toThrow();
  expect(keptInvitation()).toBe(token);
  answers.mockResolvedValueOnce(new Response('{"url":"/"}'));
  expect(await endSession()).toBe('/');
  expect(kept.size).toBe(0);
});
