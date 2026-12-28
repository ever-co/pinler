// SPDX-License-Identifier: Apache-2.0
// Why a page became a prospect, as it is kept beside it: the prompt and what the answer says.
import { text } from './texts/texts.ts';

/** The most characters a prospect keeps of a reason. */
const longest = 300;

/** The words up to a length, cut after a whole word. */
export function cut(words: string, length: number): string {
  if (words.length <= length) return words;
  const kept = words.slice(0, length - 1);
  const end = kept.lastIndexOf(' ');
  return `${(end > length / 2 ? kept.slice(0, end) : kept).trimEnd()}…`;
}

export function noteOf(prompt: string, passage?: string): string {
  const asked = cut(prompt.trim(), 110);
  const said = passage?.replace(/\s+/g, ' ').trim();
  if (!said) return text('prospectCited', { prompt: asked });
  const without = text('prospectSaid', { prompt: asked, passage: '' });
  return text('prospectSaid', { prompt: asked, passage: cut(said, longest - without.length) });
}
