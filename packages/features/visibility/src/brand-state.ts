// SPDX-License-Identifier: Apache-2.0
// What several pages of the section ask first: whether the project has a brand, and who rules on its answers.
import { ApiError } from '@ever-pinler/runtime-api-client';
import { type BrandView, getJudgeReport, getVisibilityBrand, type JudgeReportView, listVisibilitySetupModels } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { text } from './texts/texts.ts';

const reasons = ['chosen', 'no_model', 'not_connected'] as const;

/** The brand of a project, or null while it has none. */
export function createBrand(project: () => string) {
  return query(() => ({
    key: ['visibility', 'brand', project()],
    read: async (signal): Promise<{ brand: BrandView | null }> => {
      try {
        return { brand: await getVisibilityBrand({ path: { id: project() }, signal }) };
      } catch (error) {
        if (error instanceof ApiError && error.code === 'brand_not_set') return { brand: null };
        throw error;
      }
    },
  }));
}

/** The judge of a project, with how well it did on the labelled set. */
export function createJudge(project: () => string) {
  return query(() => ({
    key: ['visibility', 'judge', project()],
    read: (signal) => getJudgeReport({ path: { id: project() }, signal }),
  }));
}

/** The writing models of the workspace, those that are ready first. */
export function createModels(project: () => string) {
  return query(() => ({
    key: ['visibility', 'setup-models', project()],
    read: (signal) => listVisibilitySetupModels({ path: { id: project() }, signal }),
  }));
}

/** Who rules on the answers now, in one sentence. */
export function rulerLine(judge: JudgeReportView) {
  const model = judge.model ?? text('theChosenModel');
  if (judge.judgedBy === 'model') return text('judgedByModel', { model });
  const reason = reasons.find((one) => one === judge.namesBecause) ?? 'chosen';
  return text(`judgedByNames.${reason}`, { model });
}
