// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { visibilityTexts } from './texts/texts.ts';

const section = 'visibility';

/**
 * How answer engines speak of the brand of a project. The section opens on its overview: how often the answers name the
 * brand, beside whom, in which place and tone, and how that moved. Its brand page says which names, sites and
 * competitors the answers are read for. Its prompts page holds the questions a buyer might
 * ask, which of them the plan asks, and many added at once. Its engines
 * page chooses the engines that ask them and how often, with the monthly price before saving, and its cost page shows
 * what a month spent on each prompt and engine. Its settings page shows the judge of the answers and how accurate it
 * is on the labelled set.
 */
export const visibilityFeature = defineFeature({
  id: 'visibility',
  needs: ['visibility'],
  labels: { en: { visibility: 'Visibility', overview: 'Visibility in answers', breakdown: 'Prompts and topics', tone: 'Tone of the answers', sources: 'Sources of the answers', searches: 'Searches behind the answers', answers: 'Answers', answer: 'Answer', brand: 'Brand and competitors', prompts: 'Prompts', engines: 'Engines', cost: 'Cost', settings: 'Settings' } },
  texts: [visibilityTexts],
  routes: [
    { frame: 'workspace', section, path: '/projects/:project/visibility', title: 'overview', screen: () => import('./overview.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/visibility/breakdown', title: 'breakdown', screen: () => import('./breakdown.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/visibility/tone', title: 'tone', screen: () => import('./tone.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/visibility/sources', title: 'sources', screen: () => import('./sources.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/visibility/searches', marks: 'cited-pages', title: 'searches', screen: () => import('./searches.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/visibility/answers', title: 'answers', screen: () => import('./answers.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/visibility/answers/:answer', marks: 'answers', title: 'answer', screen: () => import('./answer.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/visibility/brand', marks: 'settings', title: 'brand', screen: () => import('./brand.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/visibility/prompts', title: 'prompts', screen: () => import('./prompts.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/visibility/engines', title: 'engines', screen: () => import('./engines.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/visibility/cost', title: 'cost', screen: () => import('./cost.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/visibility/settings', title: 'settings', screen: () => import('./settings.tsx') },
  ],
  navigation: [
    { area: 'answers', tab: 'overview', section },
    { area: 'answers', tab: 'prompts', section, path: '/prompts' },
    { area: 'answers', tab: 'share', section, path: '/breakdown' },
    { area: 'answers', tab: 'tone', section, path: '/tone' },
    { area: 'answers', tab: 'answers', section, path: '/answers' },
    { area: 'answers', tab: 'cited-pages', section, path: '/sources' },
    { area: 'answers', tab: 'engines', section, path: '/engines' },
    { area: 'answers', tab: 'cost', section, path: '/cost' },
    { area: 'answers', tab: 'settings', section, path: '/settings' },
  ],
});
