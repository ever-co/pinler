// SPDX-License-Identifier: Apache-2.0
import { defineTexts } from '@ever-pinler/runtime-strings';

export const visibilityTexts = defineTexts('visibility', { en: () => import('./en.ts') });
export const { text } = visibilityTexts;
