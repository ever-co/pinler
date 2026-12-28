// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { chatTexts } from './texts/texts.ts';

export { ASK_EVENT, type Asked, askAbout } from './ask.ts';

/**
 * The chat beside the work: a person asks in plain words, and Pinler does the work with the tools they may use, asking
 * first before anything that may cost money. It stands next to the sidebar, on the right or over the whole page.
 */
export const chatFeature = defineFeature({
  id: 'chat',
  needs: ['chat'],
  labels: { en: { chat: 'Ever SI' } },
  texts: [chatTexts],
  sidePanel: { label: 'chat', icon: 'message-square', elementId: 'ever-si-panel', section: 'si', view: () => import('./panel.tsx') },
});
