// SPDX-License-Identifier: Apache-2.0
import { beforeAll, expect, test } from 'vitest';
import { peopleHeading, personName, roleInSentence, workspaceName } from './people.ts';
import { identityTexts } from './texts/texts.ts';

beforeAll(() => identityTexts.load());

const shared = { tenant: 'user:0f6c2a9e-3b1d-4c55-9a77-2d1e8f4b6c10', ownerName: 'Marie Laurent', ownerEmail: 'marie@example.com' };

test('a workspace is named after the person who owns it', () => {
  expect(workspaceName(shared)).toBe('Marie Laurent’s workspace');
  expect(workspaceName({ ...shared, ownerName: '  ' })).toBe('marie@example.com’s workspace');
  expect(workspaceName({ tenant: 'acme-agency', ownerName: null, ownerEmail: null })).toBe('acme-agency');
  expect(peopleHeading(shared, true)).toBe('People in your workspace');
  expect(peopleHeading(shared, false)).toBe('People in Marie Laurent’s workspace');
});

test('a person without a name is called by their address', () => {
  expect(personName({ name: 'Tom Becker', email: 'tom@example.com' })).toBe('Tom Becker');
  expect(personName({ name: '', email: 'tom@example.com' })).toBe('tom@example.com');
});

test('a role stands in small letters inside a sentence', () => {
  expect(roleInSentence('viewer')).toBe('viewer');
});
