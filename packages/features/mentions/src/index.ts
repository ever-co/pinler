// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { mentionsTexts } from './texts/texts.ts';

const section = 'mentions';

/**
 * Where a project is mentioned and where it should be: the questions buyers ask answer engines, the pages the answers
 * cite, the pages and sites worth asking for a mention, and the pitches a person sends to them.
 */
export const mentionsFeature = defineFeature({
  id: 'mentions',
  needs: ['mentions'],
  labels: { en: { mentions: 'Mentions', outreachReport: 'Outreach report' } },
  texts: [mentionsTexts],
  routes: [
    { frame: 'workspace', section, path: '/projects/:project/mentions', title: 'mentions', screen: () => import('./mentions.tsx') },
    { frame: 'report', path: '/print/outreach/:project', title: 'outreachReport', access: 'print', screen: () => import('./outreach-report.tsx') },
  ],
  navigation: [{ area: 'mentions', tab: 'mentions', section }],
});
