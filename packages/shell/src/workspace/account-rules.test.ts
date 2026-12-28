// SPDX-License-Identifier: Apache-2.0
import { type AccountLink, compose, type Feature, type Viewer } from '@ever-pinler/contract-feature';
import { expect, test } from 'vitest';
import { accountLinksFor, standingOf } from './account-rules.ts';

const forAccounts = { credential: 'account', visitor: false } as const;
const link = (id: AccountLink['id'], extra: Partial<AccountLink> = {}): AccountLink => ({
  id,
  label: id,
  icon: 'users',
  to: `/account/${id}`,
  ...extra,
});

// The four links of the old frame, the link to Settings and that to all projects, as their features declare them.
const account: Feature = {
  id: 'account',
  labels: { en: { providers: 'Workspace providers', 'sign-in': 'Sign-in methods', 'integration-keys': 'Integration keys', team: 'Team' } },
  accountLinks: [
    link('providers', { to: '/providers' }),
    link('sign-in', { when: forAccounts }),
    link('integration-keys', { when: forAccounts }),
    link('team', { when: forAccounts }),
  ],
};
const platform: Feature = {
  id: 'platform',
  labels: { en: { settings: 'Settings' } },
  accountLinks: [link('settings', { to: '/settings', when: { visitor: false } })],
};
const overview: Feature = {
  id: 'overview',
  labels: { en: { 'all-projects': 'All projects' } },
  accountLinks: [link('all-projects', { to: '/portfolio' })],
};
const placed = compose([platform, account, overview]).accountLinks;

const key: Viewer = { credential: 'key', role: 'owner', visitor: false };
const member: Viewer = { credential: 'account', role: 'editor', visitor: false };
const visitor: Viewer = { credential: 'account', role: 'owner', visitor: true };

const demo: Viewer = { credential: 'key', role: 'editor', visitor: false, demoRole: 'editor' };
const local: Viewer = { credential: 'local', role: 'owner', visitor: false };

const table: [string, Viewer, string[], ReturnType<typeof standingOf>][] = [
  ['a key', key, ['all-projects', 'providers', 'settings'], 'withKey'],
  ['the demo', demo, ['all-projects', 'providers', 'settings'], 'asEditor'],
  ['the one person of a local installation', local, ['all-projects', 'providers', 'settings'], 'onThisComputer'],
  ['an account', member, ['all-projects', 'providers', 'sign-in', 'integration-keys', 'team', 'settings'], 'asEditor'],
  ['a visitor', visitor, ['all-projects', 'providers'], 'withoutAccount'],
];

test.each(table)('the menu at the foot for %s', (_who, viewer, shown, standing) => {
  expect(accountLinksFor(placed, viewer).map(({ entry }) => entry.id)).toEqual(shown);
  expect(standingOf(viewer)).toBe(standing);
});
