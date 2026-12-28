// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { auditsTexts } from './texts/texts.ts';

const section = 'audit-history';

/**
 * The site audit of a project: its health over time, its issues with how to fix each, every page a crawl read, and the
 * history of its audits with the comparison of two of them.
 */
export const auditsFeature = defineFeature({
  id: 'audits',
  needs: ['audits'],
  labels: { en: { audit: 'Audit history', issues: 'Issues of the site', pages: 'Pages of the site', page: 'One page', newCrawl: 'New crawl', history: 'History of the audits', campaign: 'Campaign trend', reviewAudits: 'Review recent site audits' } },
  texts: [auditsTexts],
  routes: [
    { frame: 'workspace', section, path: '/projects/:project/audit-history', title: 'audit', screen: () => import('./health.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/audit-history/issues', title: 'issues', screen: () => import('./issues.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/audit-history/pages', title: 'pages', screen: () => import('./pages.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/audit-history/pages/:place', title: 'page', marks: 'pages', screen: () => import('./page.tsx') },
    {
      frame: 'workspace',
      section,
      path: '/projects/:project/audit-history/new',
      title: 'newCrawl',
      when: { role: 'editor' },
      screen: () => import('./start.tsx'),
    },
    { frame: 'workspace', section, path: '/projects/:project/audit-history/history', title: 'history', screen: () => import('./history.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/audit-history/campaign/:crawl', title: 'campaign', marks: 'history', screen: () => import('./campaign.tsx') },
  ],
  // The chosen crawl goes along between the three pages that show one.
  navigation: [
    { area: 'health', tab: 'summary', section, keeps: ['crawl'] },
    { area: 'health', tab: 'issues', section, path: '/issues', keeps: ['crawl'] },
    { area: 'health', tab: 'pages', section, path: '/pages', keeps: ['crawl'] },
    { area: 'health', tab: 'history', section, path: '/history' },
  ],
  // The health of the site beside the other figures of the project, first among the cards.
  overviewCards: [{ id: 'audits-health', position: 100, view: () => import('./card.tsx') }],
  ownQuestions: [{ id: 'audits-recent', label: 'reviewAudits', position: 400, view: () => import('./answer.tsx') }],
});
