// SPDX-License-Identifier: Apache-2.0
import { forgetInvitation, keepInvitation } from '@ever-pinler/runtime-web-client';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { invitationLink, invitationToken, takeInvitation } from './invitation.ts';

const token = `${'A'.repeat(42)}_`;
const other = `${'B'.repeat(42)}-`;
let kept: Map<string, string>;
let address: URL;

function open(at: string) {
  address = new URL(at, 'https://app.example.com');
}

beforeEach(() => {
  kept = new Map();
  vi.stubGlobal('window', {
    get location() {
      return address;
    },
    history: { state: null, replaceState: (_state: unknown, _title: string, next: string) => open(next) },
    localStorage: {
      getItem: (name: string) => kept.get(name) ?? null,
      setItem: (name: string, value: string) => kept.set(name, value),
      removeItem: (name: string) => kept.delete(name),
    },
  });
});
afterEach(() => vi.unstubAllGlobals());

test('an invitation token travels in the address fragment only', () => {
  const link = invitationLink('https://app.example.com', token);
  expect(link).toBe(`https://app.example.com/join#${token}`);
  expect(new URL(link).search).toBe('');
  expect(invitationToken(new URL(link).hash)).toBe(token);
});

test.each(['', '#', '#short', `#${token}x`, `#${'A'.repeat(42)}/`])('"%s" is no token', (fragment) => {
  expect(invitationToken(fragment)).toBeUndefined();
});

test('the token leaves the address at once and is there again after a sign-in', () => {
  open(`/join?mode=signup#${token}`);
  expect(takeInvitation()).toBe(token);
  expect(address.href).toBe('https://app.example.com/join?mode=signup');
  expect(takeInvitation(), 'nothing is kept before the page asks for a sign-in').toBeUndefined();
  keepInvitation(token);
  expect(takeInvitation()).toBe(token);
  forgetInvitation();
  expect(takeInvitation()).toBeUndefined();
});

test('a newer link counts, and a link copied badly opens nothing and leaves the address as well', () => {
  keepInvitation(token);
  open(`/join#${other}`);
  expect(takeInvitation()).toBe(other);
  open(`/join#${token}.`);
  expect(takeInvitation()).toBeUndefined();
  expect(address.hash).toBe('');
});

test('a browser that keeps nothing still opens the link', () => {
  const refuse = () => {
    throw new DOMException('Not allowed', 'SecurityError');
  };
  open(`/join#${token}`);
  Object.assign(window.localStorage, { getItem: refuse, setItem: refuse, removeItem: refuse });
  expect(takeInvitation()).toBe(token);
  expect(() => keepInvitation(token)).not.toThrow();
  expect(takeInvitation()).toBeUndefined();
});
