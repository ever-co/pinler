// SPDX-License-Identifier: Apache-2.0
// The news stories a search found, and which of them an article can be about.
import { inEnglish } from '@ever-pinler/runtime-strings';
import { text } from '../texts/texts.ts';

export interface Story {
  publisher: string | null;
  publishedAt: string | null;
  /** The competitor the content settings exclude, when the story is from or about one. */
  excludedCompetitor: string | null;
  /** The headline that was planned from it. */
  headlineId: string | null;
}

/** The operation of a supplier that searches the news. */
export const newsSearch = 'news';

/** How many characters a search for news takes. */
export const longestNewsSearch = 200;

/** What the search asks for when a person typed nothing: the first topic of the site, or the name of the project. */
export function newsWords(topics: readonly string[], project: string): string {
  const topic = topics.map((words) => words.trim()).find(Boolean);
  return topic ?? project;
}

/** The day a story came out, for everybody the same. A day nobody can read is left out. */
function dayOf(moment: string | null): string | undefined {
  if (!moment || Number.isNaN(Date.parse(moment))) return undefined;
  return inEnglish.moment(moment, { dateStyle: 'medium', timeZone: 'UTC' });
}

export const storyFacts = ({ publisher, publishedAt }: Pick<Story, 'publisher' | 'publishedAt'>): string =>
  [publisher, dayOf(publishedAt)].filter(Boolean).join(' · ');

/** Why no article can be planned from a story, or nothing. */
export function storyRefusal({ excludedCompetitor, headlineId }: Pick<Story, 'excludedCompetitor' | 'headlineId'>): string | undefined {
  if (excludedCompetitor) return text('storyExcluded', { competitor: excludedCompetitor });
  if (headlineId) return text('storyPlanned');
  return undefined;
}
