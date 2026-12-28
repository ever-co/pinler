// SPDX-License-Identifier: Apache-2.0
import { defineTexts } from '@ever-pinler/runtime-strings';

export const projectTexts = defineTexts('projects', { en: () => import('./en.ts') });
export const { text } = projectTexts;
