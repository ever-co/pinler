// SPDX-License-Identifier: Apache-2.0
import { defineTexts } from '@ever-pinler/runtime-strings';

export const submissionsTexts = defineTexts('submissions', { en: () => import('./en.ts') });
export const { text } = submissionsTexts;
