// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { siteDataTexts } from './texts/texts.ts';

const section = 'site-data';

/**
 * The project's own search figures and visits, read every day from the customer's accounts: how search went, what to do
 * next, what the index says of the pages, the visits with those from answer engines, and the sources it all comes from.
 */
export const siteDataFeature = defineFeature({
  id: 'site-data',
  needs: ['site-data'],
  labels: { en: { search: 'Search performance', next: 'What to do next', indexing: 'Indexing', visits: 'Visits', social: 'Social', sources: 'Sources' } },
  texts: [siteDataTexts],
  routes: [
    { frame: 'workspace', section, path: '/projects/:project/site-data', title: 'search', screen: () => import('./search.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/site-data/next', title: 'next', screen: () => import('./next.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/site-data/indexing', title: 'indexing', screen: () => import('./indexing.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/site-data/visits', title: 'visits', screen: () => import('./visits.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/site-data/social', title: 'social', screen: () => import('./social.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/site-data/sources', title: 'sources', screen: () => import('./sources.tsx') },
  ],
  navigation: [
    { area: 'visits', tab: 'performance', section },
    { area: 'visits', tab: 'next', section, path: '/next' },
    { area: 'visits', tab: 'indexing', section, path: '/indexing' },
    { area: 'visits', tab: 'visits', section, path: '/visits' },
    { area: 'visits', tab: 'social', section, path: '/social' },
    { area: 'visits', tab: 'sources', section, path: '/sources' },
  ],
});
