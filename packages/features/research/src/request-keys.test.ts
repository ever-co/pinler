// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { requestKeys } from './request-keys.ts';

const menu = { capability: 'audit', input: { url: 'https://example.com/menu' } };
const home = { capability: 'audit', input: { url: 'https://example.com/' } };

test('a request that nobody confirmed keeps its key, also when another one stood in between', () => {
  const keys = requestKeys();
  const first = keys.of(menu);
  const other = keys.of(home);
  expect(other).not.toBe(first);
  expect(keys.of({ ...menu })).toBe(first);
});

test('a confirmed request made again is a new one', () => {
  const keys = requestKeys();
  const [first, other] = [keys.of(menu), keys.of(home)];
  keys.confirm(menu);
  expect(keys.of(menu)).not.toBe(first);
  expect(keys.of(home)).toBe(other);
});
