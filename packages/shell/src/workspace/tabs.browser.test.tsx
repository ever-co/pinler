// SPDX-License-Identifier: Apache-2.0
// The row above a page, drawn for three people from the same features.
import { compose, type Feature, type SectionRoute } from '@ever-pinler/contract-feature';
import type { Boot } from '@ever-pinler/runtime-web-client';
import { createRouter } from '@solidjs/router';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, beforeAll, expect, test } from 'vitest';
import { usePlace } from '../place.ts';
import { createSession, SessionContext } from '../session.tsx';
import { shellTexts } from '../texts/texts.ts';
import { AreaTabs } from './tabs.tsx';

beforeAll(() => shellTexts.load());
afterEach(cleanup);

const goals: SectionRoute = {
  frame: 'workspace',
  section: 'goals',
  path: '/projects/:project/goals',
  title: 'page',
  screen: () => Promise.reject(new Error('not drawn here')),
};
const feature: Feature = {
  id: 'goals',
  labels: { en: { page: 'A page' } },
  routes: [goals, { ...goals, path: '/projects/:project/goals/parts', when: { credential: 'account', visitor: false } }],
  navigation: [
    { area: 'project-settings', tab: 'goals', section: 'goals' },
    { area: 'project-settings', tab: 'parts', section: 'goals', path: '/parts' },
  ],
};
const boot: Boot = {
  session: 'account',
  member: { role: 'owner' },
  signIn: { methods: { everId: false, emailPassword: false, magicLink: false, social: [] }, legal: {}, demoRoles: [] },
  sourceOffer: true,
  modules: [],
  modulesOff: [],
};

function showGoals(changes: Partial<Boot>) {
  function Page() {
    const workspace = { place: usePlace(), project: () => 'example-shop', base: () => '/projects/example-shop' };
    return (
      <>
        <AreaTabs workspace={workspace} />
        <p>The page</p>
      </>
    );
  }
  const target = { kind: 'screen', placed: { feature, entry: goals } } as const;
  const Router = createRouter({ routes: [{ path: '*', info: { target }, component: Page }], explicitLinks: true });
  render(() => {
    const session = createSession({ ...boot, ...changes }, compose([feature]));
    return (
      <SessionContext value={session}>
        <Router>{(page) => page.children}</Router>
      </SessionContext>
    );
  });
}
const row = () => screen.queryByRole('navigation', { name: 'Project settings, pages' });

test('an owner with an account sees the tab of a page that needs an account', async () => {
  showGoals({});
  await screen.findByText('The page');
  await expect.poll(() => [...(row()?.querySelectorAll('a') ?? [])].map(({ textContent }) => textContent)).toEqual(['Goals and facts', 'Parts']);
});

test.each<[string, Partial<Boot>]>([
  ['a visitor', { visitor: { expiresAt: '2030-01-01T00:00:00Z' } }],
  ['the owner of an installation without accounts', { session: 'local', member: undefined }],
  ['an access key', { session: 'key', member: undefined }],
])('%s sees neither that tab nor a row with the single one that is left', async (_who, changes) => {
  showGoals(changes);
  await screen.findByText('The page');
  expect(row()).toBeNull();
});
