// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { overviewTexts } from './texts/texts.ts';

/** The figures of a project on its first page, and the portfolio of every project of the workspace. */
export const overviewFeature = defineFeature({
  id: 'overview',
  needs: ['overview'],
  labels: { en: { portfolio: 'Portfolio', allProjects: 'All projects' } },
  texts: [overviewTexts],
  routes: [
    { frame: 'workspace', path: '/portfolio', title: 'portfolio', access: 'member', project: 'none', screen: () => import('./portfolio.tsx') },
  ],
  accountLinks: [{ id: 'all-projects', label: 'allProjects', icon: 'layers', to: '/portfolio' }],
  homeBlocks: [{ id: 'figures', view: () => import('./overview.tsx') }],
});
