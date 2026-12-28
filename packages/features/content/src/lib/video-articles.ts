// SPDX-License-Identifier: Apache-2.0
// What Pinler read of a video that an article is written from.
import { inEnglish } from '@ever-pinler/runtime-strings';
import { text } from '../texts/texts.ts';

export interface Transcript {
  channel: string | null;
  words: number;
  /** The writer gets only the first part of a long video. */
  truncated: boolean;
}

/** The operation of a supplier that reads what a video says. */
export const videoReading = 'transcript';

/** The channel, and how much of what the video says the writer gets. */
export function transcriptFacts({ channel, words, truncated }: Transcript): string {
  const read = { count: words, words: inEnglish.number(words) };
  const part = truncated ? text('firstWordsRead', read) : text('wordsRead', read);
  return [channel, part].filter(Boolean).join(' · ');
}
