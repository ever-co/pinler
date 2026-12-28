// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { researchTexts } from './texts/texts.ts';

const base = '/projects/:project';

/**
 * Research by hand: choose a supplier and its operation, see what one run costs before it starts, then read the runs of
 * a project and what each one found, with what to do about it. A run can be kept as a brief to hand on, and research
 * can repeat on a schedule or wait on the watchlist. What the runs advise becomes the action plan of the project, and
 * what they found adds up to figures on its overview, with the newest runs below them. Ever SI answers questions about
 * all of it without a model, and starts one run from the conversation once a person has seen its price. The month of
 * the workspace, with what is left of its limit, stands on the providers page.
 */
export const researchFeature = defineFeature({
  id: 'research',
  needs: ['research'],
  labels: {
    en: {
      research: 'New research',
      runs: 'Run history',
      cohorts: 'Answer comparisons',
      run: 'Run evidence',
      briefs: 'Briefs',
      schedules: 'Schedules',
      watchlist: 'Watchlist',
      actions: 'Action plan',
      startResearch: 'Start new research',
      summarizeVisibility: 'Summarize visibility',
      reviewActions: 'Review the action plan',
      showRuns: 'Show recent research',
      showChecks: 'Show saved checks',
      findBriefs: 'Find research briefs',
      findText: 'Find text in recent evidence',
    },
  },
  texts: [researchTexts],
  routes: [
    {
      frame: 'workspace',
      section: 'research',
      path: `${base}/research`,
      title: 'research',
      when: { role: 'editor' },
      screen: () => import('./new.tsx'),
    },
    { frame: 'workspace', section: 'runs', path: `${base}/runs`, title: 'runs', screen: () => import('./runs.tsx') },
    { frame: 'workspace', section: 'runs', path: `${base}/runs/:run`, title: 'run', screen: () => import('./run.tsx') },
    { frame: 'workspace', section: 'answer-cohorts', path: `${base}/answer-cohorts`, title: 'cohorts', screen: () => import('./cohorts.tsx') },
    { frame: 'workspace', section: 'briefs', path: `${base}/briefs`, title: 'briefs', screen: () => import('./briefs.tsx') },
    { frame: 'workspace', section: 'schedules', path: `${base}/schedules`, title: 'schedules', screen: () => import('./schedules.tsx') },
    { frame: 'workspace', section: 'watchlist', path: `${base}/watchlist`, title: 'watchlist', screen: () => import('./watchlist.tsx') },
    { frame: 'workspace', section: 'actions', path: `${base}/actions`, title: 'actions', screen: () => import('./actions.tsx') },
  ],
  navigation: [
    { area: 'research', tab: 'new', section: 'research' },
    { area: 'research', tab: 'runs', section: 'runs' },
    { area: 'answers', tab: 'comparisons', section: 'answer-cohorts' },
    { area: 'research', tab: 'briefs', section: 'briefs' },
    { area: 'research', tab: 'schedules', section: 'schedules' },
    { area: 'research', tab: 'watchlist', section: 'watchlist' },
    { area: 'home', tab: 'actions', section: 'actions' },
  ],
  overviewCards: [
    { id: 'research-figures', position: 50, view: () => import('./figures.tsx') },
    { id: 'research-recent', position: 60, view: () => import('./recent.tsx') },
  ],
  ownQuestions: [
    {
      id: 'research-start',
      label: 'startResearch',
      position: 100,
      takesRequest: true,
      when: { role: 'editor' },
      view: () => import('./answers/start.tsx'),
    },
    { id: 'research-visibility', label: 'summarizeVisibility', position: 200, view: () => import('./answers/visibility.tsx') },
    { id: 'research-actions', label: 'reviewActions', position: 500, view: () => import('./answers/actions.tsx') },
    { id: 'research-runs', label: 'showRuns', position: 600, view: () => import('./answers/runs.tsx') },
    { id: 'research-watchlist', label: 'showChecks', position: 700, view: () => import('./answers/watchlist.tsx') },
    { id: 'research-briefs', label: 'findBriefs', position: 800, view: () => import('./answers/briefs.tsx') },
    { id: 'research-find', label: 'findText', position: 900, view: () => import('./answers/find.tsx') },
  ],
  providerSections: [{ id: 'usage', position: 900, view: () => import('./usage.tsx') }],
  headingActions: [
    { area: 'home', section: 'research', label: 'research', icon: 'search' },
    { area: 'research', section: 'research', label: 'research', icon: 'search' },
  ],
  fragments: ['finding-', 'brief-', 'watch-'],
  sharedKeys: ['run', 'schedules', 'watchlist'],
});
