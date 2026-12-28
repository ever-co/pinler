// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { missingRole, type Viewer } from './index.ts';

const viewer: Viewer = { credential: 'account', role: 'viewer', visitor: false };

test('names the role a person lacks, when nothing else keeps them out', () => {
  expect(missingRole({ role: 'owner' }, viewer)).toBe('owner');
  expect(missingRole({ role: 'editor', credential: 'account' }, viewer)).toBe('editor');
});

test('names no role where the role is enough, or where another condition fails as well', () => {
  expect(missingRole(undefined, viewer)).toBeUndefined();
  expect(missingRole({ role: 'viewer' }, viewer)).toBeUndefined();
  expect(missingRole({ role: 'owner' }, { ...viewer, role: 'owner' })).toBeUndefined();
  expect(missingRole({ role: 'owner', credential: 'key' }, viewer)).toBeUndefined();
  expect(missingRole({ credential: 'key' }, viewer)).toBeUndefined();
});
