// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { contentTexts } from './texts/texts.ts';

const section = 'content';

/** The articles of a project: what they cover, which headlines are planned, and the order they are written in. */
export const contentFeature = defineFeature({
  id: 'content',
  needs: ['content'],
  labels: { en: { content: 'Content' } },
  texts: [contentTexts],
  routes: [{ frame: 'workspace', section, path: '/projects/:project/content', title: 'content', screen: () => import('./content.tsx') }],
  navigation: [{ area: 'content', tab: 'content', section }],
});
