// SPDX-License-Identifier: Apache-2.0
import { defineTexts } from '@ever-pinler/runtime-strings';

export const chatTexts = defineTexts('chat', { en: () => import('./en.ts') });
export const { text } = chatTexts;
