// SPDX-License-Identifier: Apache-2.0
import { defineTexts } from '@ever-pinler/runtime-strings';

export const siteDataTexts = defineTexts('site-data', { en: () => import('./en.ts') });
export const { text } = siteDataTexts;
