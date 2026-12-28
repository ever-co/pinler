// SPDX-License-Identifier: Apache-2.0
import type { Observation } from '@ever-pinler/runtime-api-client/api';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { indexKindOf, wordsOf } from './findings.ts';
import { text } from './texts/texts.ts';

const knownOperations = [
  'audit',
  'keywords',
  'rank',
  'local-grid',
  'backlinks',
  'domain',
  'answers',
  'market-sources',
  'market-history',
  'performance',
  'traffic',
  'videos',
] as const;
type KnownOperation = (typeof knownOperations)[number];
const isKnown = (id: string): id is KnownOperation => (knownOperations as readonly string[]).includes(id);

/** The name of a research operation as people know it; an operation the app does not know reads as its id. */
export function operationName(id: string): string {
  return isKnown(id) ? text(`operation.${id}`) : id.replaceAll('-', ' ');
}

/** The answer engine an index was read for, as people know it; one the app does not know keeps the supplier's name. */
export function platformName(id: string): string {
  if (id === 'google') return text('platform.google');
  return id === 'chat_gpt' ? text('platform.chat_gpt') : id;
}

/** The name of a finding. One without a name says so. */
export const labelOf = (observation: Observation) => observation.label.trim() || text('unlabeled');

/** The kind of a finding as people read it. */
export function kindName(observation: Observation): string {
  const index = indexKindOf(observation);
  return index ? text(`index.${index}`) : wordsOf(observation.kind);
}

/** The value as a person reads it. One the supplier did not report says so, and never reads as zero. */
export function figureOf({ value }: Pick<Observation, 'value'>): string {
  if (value === null || value === '') return text('unavailable');
  return typeof value === 'number' ? inBrowserLanguage.number(value, { maximumFractionDigits: 4 }) : value;
}
