// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { reportsTexts } from './texts/texts.ts';

/**
 * The library of saved views: a report with its filters, kept under a name to open again. The view that saves one
 * stands beside the settings of each report, whichever feature shows the report. Ever SI also answers from here which
 * buyer questions name a competitor and leave the project out. The link of an agency report opens a page of its own,
 * without an account.
 */
export const reportsFeature = defineFeature({
  id: 'reports',
  needs: ['reports'],
  labels: {
    en: {
      savedViews: 'Saved views',
      findGaps: 'Find buyer questions with citation gaps',
      reports: 'Reports',
      agencyReports: 'Agency reports',
      sharedAgency: 'Shared agency report',
    },
  },
  texts: [reportsTexts],
  routes: [
    { frame: 'workspace', section: 'saved-views', path: '/projects/:project/saved-views', title: 'savedViews', screen: () => import('./library.tsx') },
    { frame: 'workspace', section: 'reports', path: '/projects/:project/reports', title: 'reports', screen: () => import('./project-reports.tsx') },
    { frame: 'workspace', section: 'agency-reports', path: '/projects/:project/agency-reports', title: 'agencyReports', screen: () => import('./agency-reports.tsx') },
    { frame: 'bare', path: '/shared/agency/:report', title: 'sharedAgency', access: 'public', screen: () => import('./shared-agency.tsx') },
  ],
  navigation: [
    { area: 'reports', tab: 'reports', section: 'reports' },
    { area: 'reports', tab: 'agency', section: 'agency-reports' },
    { area: 'research', tab: 'saved-views', section: 'saved-views' },
  ],
  ownQuestions: [{ id: 'reports-topic-gaps', label: 'findGaps', position: 300, view: () => import('./gaps.tsx') }],
  reportTools: [{ id: 'save-view', position: 100, view: () => import('./save.tsx') }],
});
