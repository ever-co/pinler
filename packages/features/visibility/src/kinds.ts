// SPDX-License-Identifier: Apache-2.0
import { text } from './texts/texts.ts';

const known = ['own', 'competitor', 'news', 'press', 'blog', 'community', 'directory', 'reference', 'public', 'shop', 'video', 'social', 'other'] as const;

/** A kind of site in words. One that the workspace named itself reads as it was written. */
export const kindLabel = (kind: string) => {
  const found = known.find((one) => one === kind);
  return found ? text(`kindIs.${found}`) : kind;
};

/** The kind a person wrote: the words shown for a known kind mean that kind. An empty field names none. */
export function kindWritten(words: string) {
  const written = words.trim();
  const found = known.find((one) => kindLabel(one).toLowerCase() === written.toLowerCase());
  return found ?? (written || null);
}
