// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { homeTexts } from './texts/texts.ts';

/** The first page of a project. It needs no module, so it opens on every server and shows what the others bring. */
export const homeFeature = defineFeature({
  id: 'home',
  labels: { en: { overview: 'Overview' } },
  texts: [homeTexts],
  routes: [
    { frame: 'workspace', section: 'overview', path: '/projects/:project/overview', title: 'overview', screen: () => import('./home.tsx') },
  ],
  navigation: [{ area: 'home', tab: 'overview', section: 'overview' }],
});
