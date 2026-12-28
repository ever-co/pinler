// SPDX-License-Identifier: Apache-2.0
import { defineFeature } from '@ever-pinler/contract-feature';
import { projectTexts } from './texts/texts.ts';

/** New project, the start of a workspace that has none yet, and the proof that a project's site belongs to it. */
export const projectsFeature = defineFeature({
  id: 'projects',
  labels: { en: { create: 'Create project' } },
  texts: [projectTexts],
  overviewCards: [{ id: 'site-ownership', position: 900, view: () => import('./site-ownership.tsx') }],
  emptyWorkspace: { title: 'create', view: () => import('./new-project.tsx') },
});
