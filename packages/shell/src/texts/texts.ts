// SPDX-License-Identifier: Apache-2.0
import { defineTexts } from '@ever-pinler/runtime-strings';

/** The app loads these before it draws anything. */
export const shellTexts = defineTexts('shell', { en: () => import('./en.ts') });
export const { text } = shellTexts;
