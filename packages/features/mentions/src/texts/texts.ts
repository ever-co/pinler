// SPDX-License-Identifier: Apache-2.0
import { defineTexts } from '@ever-pinler/runtime-strings';

export const mentionsTexts = defineTexts('mentions', { en: () => import('./en.ts') });
export const { text } = mentionsTexts;
