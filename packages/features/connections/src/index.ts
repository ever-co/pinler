// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { connectionsTexts } from './texts/texts.ts';

const section = 'providers';
const page = () => import('./page.tsx');

/**
 * The providers page: the suppliers of research and every other plugin a workspace keeps keys for, each with its keys,
 * whether it is on, and what the last check of its keys found. Other features add their own rows to it.
 */
export const connectionsFeature = defineFeature({
  id: 'connections',
  needs: ['connections'],
  labels: { en: { providers: 'Providers', workspaceProviders: 'Workspace providers' } },
  texts: [connectionsTexts],
  routes: [
    { frame: 'workspace', section, path: '/projects/:project/providers', title: 'providers', screen: page },
    { frame: 'workspace', path: '/providers', title: 'providers', access: 'member', project: 'first', marks: section, screen: page },
  ],
  navigation: [{ area: 'connections', tab: 'connections', section }],
  accountLinks: [{ id: 'providers', label: 'workspaceProviders', icon: 'plug', to: '/providers' }],
  sharedKeys: ['providers', 'providerSettings'],
  fragments: ['provider-', 'writing-models'],
});
