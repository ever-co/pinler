// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { toolboxTexts } from './texts/texts.ts';

const section = 'toolbox';
const base = '/projects/:project/toolbox';

/**
 * The tools of the catalog for marketing, sales and search: find a job, a tool or a recipe, see its price, run it with
 * the workspace's own keys, and read the runs, the connections, the budget and the switch of people search.
 */
export const toolboxFeature = defineFeature({
  id: 'toolbox',
  needs: ['toolbox'],
  labels: {
    en: {
      toolbox: 'Toolbox',
      tool: 'Tool',
      job: 'Job',
      recipe: 'Recipe',
      runs: 'Runs of tools',
      run: 'Run',
      connections: 'Connections',
      connection: 'Connection',
      settings: 'Budget and people search',
    },
  },
  texts: [toolboxTexts],
  routes: [
    { frame: 'workspace', section, path: base, title: 'toolbox', screen: () => import('./find.tsx') },
    { frame: 'workspace', section, path: `${base}/tools/:tool`, title: 'tool', marks: 'find', screen: () => import('./tool.tsx') },
    { frame: 'workspace', section, path: `${base}/jobs/:job`, title: 'job', marks: 'find', screen: () => import('./job.tsx') },
    { frame: 'workspace', section, path: `${base}/recipes/:recipe`, title: 'recipe', marks: 'find', screen: () => import('./recipe.tsx') },
    { frame: 'workspace', section, path: `${base}/runs`, title: 'runs', screen: () => import('./runs.tsx') },
    { frame: 'workspace', section, path: `${base}/runs/:run`, title: 'run', marks: 'runs', screen: () => import('./run.tsx') },
    { frame: 'workspace', section, path: `${base}/connections`, title: 'connections', screen: () => import('./connections.tsx') },
    { frame: 'workspace', section, path: `${base}/connections/:service`, title: 'connection', marks: 'connections', screen: () => import('./connection.tsx') },
    { frame: 'workspace', section, path: `${base}/settings`, title: 'settings', screen: () => import('./settings.tsx') },
  ],
  navigation: [
    { area: 'toolbox', tab: 'find', section },
    { area: 'toolbox', tab: 'runs', section, path: '/runs' },
    { area: 'toolbox', tab: 'connections', section, path: '/connections' },
    { area: 'toolbox', tab: 'settings', section, path: '/settings' },
  ],
});
