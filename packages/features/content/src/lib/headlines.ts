// SPDX-License-Identifier: Apache-2.0
// What a person types into the plan, and what the plan says about each headline, apart from the screens.
import type {
  AddContentHeadlinesResult,
  ContentSuggestions,
  HeadlineEvidence,
  HeadlineSource,
  SkippedHeadline,
} from '@ever-pinler/runtime-api-client/api';
import { inEnglish } from '@ever-pinler/runtime-strings';
import { text } from '../texts/texts.ts';
import { inParts } from './lists.ts';

/** How many headlines the server takes at once. */
export const headlinesAtOnce = 100;

/** What a person typed one item per line, without blank lines and the spaces around each. */
export function linesOf(typed: string): string[] {
  return typed
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
}

/** The headlines in parts, each as large as the server takes. */
export const partsOf = (headlines: readonly string[]): string[][] => inParts(headlines, headlinesAtOnce);

/** What came of the headlines a person added, over all parts. */
export interface Added {
  skipped: SkippedHeadline[];
  /** The headlines that were not sent, because a part before them or their own failed. */
  left: string[];
  /** Why the rest was not sent. */
  error?: unknown;
}

type Send = (headlines: readonly string[]) => Promise<Pick<AddContentHeadlinesResult, 'skipped'>>;

/**
 * Sends the headlines part by part, in their order. A part that fails ends it: what came before stays added, and the
 * rest is handed back. A skipped headline keeps the number of its line in the whole list.
 */
export async function addInParts(headlines: readonly string[], send: Send): Promise<Added> {
  const skipped: SkippedHeadline[] = [];
  let sent = 0;
  for (const part of partsOf(headlines)) {
    try {
      const answer = await send(part);
      skipped.push(...answer.skipped.map((item) => ({ ...item, index: item.index + sent })));
    } catch (error) {
      return { skipped, left: headlines.slice(sent), error };
    }
    sent += part.length;
  }
  return { skipped, left: [] };
}

export function skippedLine(item: Pick<SkippedHeadline, 'index' | 'headline' | 'reason'>): string {
  const { index, headline, reason } = item;
  if (headline) return text('skippedHeadline', { headline, reason });
  return text('skippedLine', { line: index + 1, reason });
}

/** What is known about the query behind a suggestion: how often it is searched, how hard it is, and who ranks. */
export function evidenceLine(evidence: HeadlineEvidence | null): string | null {
  if (!evidence) return null;
  const { keyword, volume, difficulty, competitor, position } = evidence;
  const facts: string[] = [];
  if (volume !== null) facts.push(text('searches', { volume: inEnglish.number(volume) }));
  if (difficulty !== null) facts.push(text('difficulty', { difficulty: Math.round(difficulty) }));
  if (competitor && position) facts.push(text('ranks', { competitor, position }));
  if (evidence.kind === 'keyword-suggestion') facts.push(text('searchSuggestion'));
  if (facts.length === 0) return text('fromQuery', { keyword });
  return text('fromQueryWith', { keyword, facts: facts.join(', ') });
}

type Story = Pick<HeadlineSource, 'publisher'> & Partial<Pick<HeadlineSource, 'kind'>>;

/** The news story or the video an article is about. */
export function reportsOn({ kind, publisher }: Story): string {
  if (kind === 'video') return publisher ? text('fromVideoBy', { publisher }) : text('fromVideo');
  return publisher ? text('fromStoryBy', { publisher }) : text('fromStory');
}

export function sourceLinkLabel({ kind }: Pick<HeadlineSource, 'kind'>): string {
  if (kind === 'video') return text('watchVideo');
  return text('readStory');
}

/** What a search for suggestions brought, and what to do when it brought nothing. */
export function suggestionsResult({ summary }: Pick<ContentSuggestions, 'summary'>): string {
  const { inserted, available, refused } = summary;
  if (inserted === 0 && available === 0) return text('allInPlan');
  if (inserted === 0) return text('nonePassed', { count: refused });
  const added = text('headlinesAdded', { count: inserted });
  if (refused === 0) return added;
  return `${added} ${text('ruledOut', { count: refused })}`;
}
