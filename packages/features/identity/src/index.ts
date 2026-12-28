// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { identityTexts } from './texts/texts.ts';

const accountOnly = { credential: 'account', visitor: false } as const;
const accountPage = { frame: 'workspace', access: 'account', project: 'none' } as const;

/**
 * Signing in: the card at every address without a session, the page that sets a new password, the start without an
 * account with the banner above its workspace, the notice above the public demo, the page an invitation opens, and the
 * account pages of the ways to sign in, the keys for other programs and the team. It needs no module: before a session
 * the boot document names none, and a server without accounts still takes a workspace key.
 */
export const identityFeature = defineFeature({
  id: 'identity',
  labels: {
    en: {
      resetPassword: 'Reset your password',
      start: 'Opening your workspace',
      join: 'Join a workspace',
      signInMethods: 'Sign-in methods',
      integrationKeys: 'Integration keys',
      team: 'Team',
    },
  },
  texts: [identityTexts],
  signInScreen: () => import('./sign-in.tsx'),
  routes: [
    {
      path: '/reset-password',
      title: 'resetPassword',
      frame: 'bare',
      access: 'public',
      screen: () => import('./reset-password.tsx'),
    },
    { path: '/start', title: 'start', frame: 'bare', access: 'public', screen: () => import('./start.tsx') },
    { path: '/join', title: 'join', frame: 'bare', access: 'public', screen: () => import('./join.tsx') },
    { ...accountPage, path: '/account/sign-in', title: 'signInMethods', screen: () => import('./sign-in-methods.tsx') },
    {
      ...accountPage,
      path: '/account/integration-keys',
      title: 'integrationKeys',
      screen: () => import('./integration-keys.tsx'),
    },
    { ...accountPage, path: '/account/team', title: 'team', screen: () => import('./team.tsx') },
  ],
  banners: [
    { id: 'visitor', when: { visitor: true }, view: () => import('./visitor-banner.tsx') },
    { id: 'demo', when: { demo: true }, view: () => import('./demo-notice.tsx') },
  ],
  accountLinks: [
    { id: 'sign-in', label: 'signInMethods', icon: 'key-round', to: '/account/sign-in', when: accountOnly },
    {
      id: 'integration-keys',
      label: 'integrationKeys',
      icon: 'cable',
      to: '/account/integration-keys',
      when: accountOnly,
    },
    { id: 'team', label: 'team', icon: 'users', to: '/account/team', when: accountOnly },
  ],
});
