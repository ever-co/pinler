// SPDX-License-Identifier: Apache-2.0
/** Long values in a step: the beginning is enough to know them, and the whole stands one press away. */

/** How many characters of a long value stand there at first. */
const BEGINNING = 400;
/** A value a little longer than that stands there whole: opening it for a few words would only cost a press. */
const WHOLE = 480;

/** The beginning of a long value and how many characters follow it, or nothing when it stands there whole. */
export function beginningOf(value: string): { beginning: string; more: number } | undefined {
  if (value.length <= WHOLE) return undefined;
  // By character, so no letter and no emoji of two units is cut in half.
  const characters = [...value];
  if (characters.length <= WHOLE) return undefined;
  return { beginning: characters.slice(0, BEGINNING).join('').trimEnd(), more: characters.length - BEGINNING };
}
