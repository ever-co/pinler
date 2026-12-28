// SPDX-License-Identifier: Apache-2.0
import { beforeEach, expect, test, vi } from 'vitest';
import { keepRequest, pendingRequest, readRequestFromAddress, siteInRequest, takeRequestFor } from './index.ts';

const kept = new Map<string, string>();
const storage = {
  getItem: (key: string) => kept.get(key) ?? null,
  setItem: (key: string, value: string) => void kept.set(key, value),
  removeItem: (key: string) => void kept.delete(key),
};
beforeEach(() => {
  kept.clear();
  vi.stubGlobal('sessionStorage', storage);
});

test('a request is handed over once, to its project', () => {
  keepRequest({ text: 'Study example.com', projectId: 'p1' });
  expect(kept.has('pinler.start.request')).toBe(true);
  expect(takeRequestFor('p2')).toBeNull();
  expect(takeRequestFor('p1')).toEqual({ text: 'Study example.com', projectId: 'p1' });
  expect(pendingRequest()).toBeNull();
  keepRequest({ text: 'Study example.com', projectId: 'p1', waits: true });
  expect(takeRequestFor('p1')).toEqual({ text: 'Study example.com', projectId: 'p1', waits: true });
});

test.each(['{broken', '[]', '{"text":""}', '{"text":5}', 'null'])('nothing useful is kept: %s', (value) => {
  kept.set('pinler.start.request', value);
  expect(pendingRequest()).toBeNull();
});

test('storage that refuses is no error', () => {
  vi.stubGlobal('sessionStorage', {
    getItem: () => { throw new Error('refused'); },
    setItem: () => { throw new Error('refused'); },
  });
  expect(() => keepRequest({ text: 'Study example.com' })).not.toThrow();
  expect(pendingRequest()).toBeNull();
});

test.each([
  ['Check https://www.Example.com/pricing please', 'example.com'],
  ['How does shop.example.com. do?', 'shop.example.com'],
  ['Write a robots.txt', null],
  ['We use node.js', null],
  ['Nothing named here', null],
])('finds the site in "%s"', (text, site) => {
  expect(siteInRequest(text)).toBe(site);
});

test.each([
  ['/start#prompt=Audit%20acme.example%20', 'Audit acme.example', '/start'],
  ['/start?prompt=Audit+acme.example&ref=home', 'Audit acme.example', '/start?ref=home'],
  ['/start?prompt=sent#prompt=typed', 'typed', '/start'],
])('takes the request out of %s', (address, request, left) => {
  const replaceState = vi.fn();
  const location = { href: `https://app.example.com${address}` };
  vi.stubGlobal('window', { location, history: { state: { depth: 2 }, replaceState } });
  expect(readRequestFromAddress()).toBe(request);
  expect(replaceState).toHaveBeenCalledExactlyOnceWith({ depth: 2 }, '', left);
});

test('a request is cut at 800 characters, and an address without one stays as it is', () => {
  const replaceState = vi.fn();
  const visit = (href: string) => vi.stubGlobal('window', { location: { href }, history: { state: null, replaceState } });
  visit(`https://app.example.com/start?prompt=${'a'.repeat(900)}`);
  expect(readRequestFromAddress()).toHaveLength(800);
  replaceState.mockClear();
  visit('https://app.example.com/start?ref=home#prompt=+');
  expect(readRequestFromAddress()).toBeNull();
  expect(replaceState).not.toHaveBeenCalled();
});
