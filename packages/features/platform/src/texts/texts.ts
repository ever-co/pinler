// SPDX-License-Identifier: Apache-2.0
import { defineTexts } from '@ever-pinler/runtime-strings';

export const platformTexts = defineTexts('platform', { en: () => import('./en.ts') });
export const { text } = platformTexts;
