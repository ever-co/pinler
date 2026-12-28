// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { submissionsTexts } from './texts/texts.ts';

const section = 'submissions';
const press = 'press';

/**
 * Directory and list submissions of a project: the product profile every entry is built from, the destinations that
 * fit it, and each entry from its draft to the listing. A person sends every web form; Pinler prepares and follows.
 */
export const submissionsFeature = defineFeature({
  id: 'submissions',
  needs: ['submissions'],
  labels: {
    en: {
      submissions: 'Submissions',
      profile: 'Product profile',
      local: 'Local listings',
      entry: 'Entry',
      report: 'Submissions report',
      sharedReport: 'Shared submissions report',
      press: 'Press',
    },
  },
  texts: [submissionsTexts],
  routes: [
    { frame: 'workspace', section, path: '/projects/:project/submissions', title: 'submissions', screen: () => import('./submissions.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/submissions/profile', title: 'profile', screen: () => import('./profile.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/submissions/local', title: 'local', screen: () => import('./local.tsx') },
    { frame: 'workspace', section, path: '/projects/:project/submissions/entries/:entry', title: 'entry', marks: 'submissions', screen: () => import('./entry.tsx') },
    { frame: 'workspace', section: press, path: '/projects/:project/press', title: 'press', screen: () => import('./press.tsx') },
    { frame: 'report', path: '/print/submissions/:project', title: 'report', access: 'print', screen: () => import('./report.tsx') },
    { frame: 'bare', path: '/shared/submissions/:project', title: 'sharedReport', access: 'public', screen: () => import('./shared-report.tsx') },
  ],
  navigation: [
    { area: 'submissions', tab: 'submissions', section },
    { area: 'submissions', tab: 'profile', section, path: '/profile' },
    { area: 'submissions', tab: 'local', section, path: '/local' },
    { area: 'press', tab: 'press', section: press },
  ],
  // The row "GitHub" of the providers page, whose `#provider-` ids belong to that page.
  providerSections: [{ id: 'github', position: 100, view: () => import('./github.tsx') }],
});
