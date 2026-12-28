// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { alertsTexts } from './texts/texts.ts';

const section = 'alerts';

/**
 * The alerts of a project: its inbox, newest first, and the rules that say which kinds of alert it hears about and where.
 * Every kind comes from a module of the server, such as a listing that disappeared or clicks from search that fell.
 */
export const alertsFeature = defineFeature({
  id: 'alerts',
  needs: ['alerts'],
  labels: { en: { alerts: 'Alerts' } },
  texts: [alertsTexts],
  routes: [{ frame: 'workspace', section, path: '/projects/:project/alerts', title: 'alerts', screen: () => import('./alerts.tsx') }],
  navigation: [{ area: 'alerts', tab: 'alerts', section }],
  // What happened lately, on the overview of the project, after the health of its site.
  overviewCards: [{ id: 'alerts-recent', position: 200, view: () => import('./card.tsx') }],
});
