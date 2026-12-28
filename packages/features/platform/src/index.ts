// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { platformTexts } from './texts/texts.ts';

// The server keeps visitors out: their workspace ends with their visit.
const forMembers = { visitor: false } as const;

/** Settings, and in them the modules and plugins of the workspace. */
export const platformFeature = defineFeature({
  id: 'platform',
  needs: ['platform'],
  labels: { en: { settings: 'Settings', modules: 'Modules and plugins' } },
  texts: [platformTexts],
  accountLinks: [{ id: 'settings', label: 'settings', icon: 'settings', to: '/settings', when: forMembers }],
  settingsSections: [
    { id: 'modules', label: 'modules', position: 10, when: forMembers, view: () => import('./page.tsx') },
  ],
  fragments: ['plugin-'],
});
