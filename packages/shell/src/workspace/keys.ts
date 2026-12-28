// SPDX-License-Identifier: Apache-2.0
// The rules of single keys, apart from the page: which letter opens what, and where a key is none because a person
// writes, chooses or answers a question.
import type { AreaId, PlacedArea } from '@ever-pinler/contract-feature';
import { areaTexts, tabName } from '../texts/areas.ts';

/** The letter of an area after "g". An area nobody fills has no page, so its letter opens nothing. */
const areaLetters: Readonly<Partial<Record<AreaId, string>>> = {
  home: 'h',
  inbox: 'i',
  alerts: 'a',
  research: 'r',
  people: 'p',
  campaigns: 'c',
};
const turnLetter = 't';

export interface KeyPlace {
  letter: string;
  name: string;
  /** Below the project. */
  address: string;
}

/** The places that have a letter, in the order of the menu. */
export function keyPlaces(areas: readonly PlacedArea[]): KeyPlace[] {
  return areas.flatMap(({ id, tabs }): KeyPlace[] => {
    const letter = areaLetters[id];
    const [first] = tabs;
    if (!letter || !first) return [];
    const area = { letter, name: areaTexts[id].name, address: first.address };
    const turn = id === 'home' ? tabs.find(({ entry }) => entry.tab === 'turn') : undefined;
    if (!turn) return [area];
    return [area, { letter: turnLetter, name: tabName('home', 'turn'), address: turn.address }];
  });
}

type Keys = Pick<KeyboardEvent, 'key' | 'code' | 'metaKey' | 'ctrlKey' | 'altKey' | 'repeat' | 'isComposing' | 'defaultPrevented'>;

/** The letter of a single key, also on a keyboard of another script, or "?" and "Enter". */
export function singleKey(event: Keys): string | undefined {
  const isHeld = event.metaKey || event.ctrlKey || event.altKey;
  if (isHeld || event.repeat || event.isComposing || event.defaultPrevented || typeof event.key !== 'string') return undefined;
  if (event.key === '?' || event.key === 'Enter') return event.key;
  if (/^[a-z]$/i.test(event.key)) return event.key.toLowerCase();
  // A key of one letter in another script stands where the Latin one does.
  const isLetter = /^\p{L}$/u.test(event.key);
  return isLetter ? /^Key([A-Z])$/.exec(event.code)?.[1]?.toLowerCase() : undefined;
}

/** How long "g" waits for its letter. */
const waitingTime = 1500;

/** What one key asks for. */
export type KeyMeaning =
  | { asks: 'wait' | 'keys' | 'next' | 'previous' }
  | { asks: 'place'; letter: string }
  | { asks: 'row'; key: string };

/**
 * Reads the keys of a person one after the other. The letter after "g" means a place and nothing else: where it has
 * none, it does nothing, because the same letter alone answers a row of a list or closes it.
 */
export function createKeyReader() {
  let waitsSince: number | undefined;
  return (key: string, now: number): KeyMeaning => {
    const isAfterG = waitsSince !== undefined && now - waitsSince < waitingTime;
    waitsSince = key === 'g' ? now : undefined;
    if (key === 'g') return { asks: 'wait' };
    if (key === '?') return { asks: 'keys' };
    if (isAfterG && key.length === 1) return { asks: 'place', letter: key };
    if (key === 'j') return { asks: 'next' };
    if (key === 'k') return { asks: 'previous' };
    return { asks: 'row', key };
  };
}

const writing = 'input:not([type="checkbox"], [type="radio"], [type="button"], [type="submit"]), textarea, select, [contenteditable]';
const choosing = '[role="menu"], [role="listbox"], [role="combobox"]';
const inFront = '[role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"]';

const isShown = (element: Element) => element.getClientRects().length > 0;

export interface Around {
  /** The side panel, where a person talks. */
  panel: Element | null;
  /** The last press or the last focus was in the panel. A button that goes away there leaves the focus to nobody. */
  wasInPanel: boolean;
  /** The open page. On little room the panel stands in its place. */
  page: Element | null;
}

/** Whether a key pressed here belongs to what the person is in. */
export function isTaken(target: EventTarget | null, { panel, wasInPanel, page }: Around): boolean {
  if (!(target instanceof Element)) return false;
  if (target.closest(`${writing}, ${choosing}`)) return true;
  if (panel && isShown(panel) && (wasInPanel || panel.contains(target))) return true;
  if (page && !isShown(page)) return true;
  return document.querySelector(inFront) !== null;
}
