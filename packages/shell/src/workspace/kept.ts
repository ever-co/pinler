// SPDX-License-Identifier: Apache-2.0
// What a person set for the menu and the keys in this browser. The entries of the menu belong to the project and are the same for
// everybody who opens it.
import { type AreaGroup, areaGroups } from '@ever-pinler/contract-feature';
import { createSignal } from 'solid-js';
import type { Folds } from './menu.ts';

export const foldsStorageKey = 'pinler-menu-folds';

/** Reads what the storage holds. What it does not know is left out, so an old or a broken value folds nothing. */
export function foldsFrom(kept: string | null): Folds {
  try {
    const value: unknown = JSON.parse(kept ?? 'null');
    if (typeof value !== 'object' || value === null) return {};
    const known = Object.entries(value).filter(
      ([group, isFolded]) => areaGroups.some(({ id }) => id === group) && typeof isFolded === 'boolean',
    );
    return Object.fromEntries(known);
  } catch {
    return {};
  }
}

function readKept(): Folds {
  try {
    return foldsFrom(localStorage.getItem(foldsStorageKey));
  } catch {
    return {};
  }
}

const [folds, setFolds] = createSignal<Folds>(typeof window === 'undefined' ? {} : readKept());

export const menuFolds = folds;

export const singleKeysStorageKey = 'pinler-single-keys';

function readSingleKeys(): boolean {
  try {
    return localStorage.getItem(singleKeysStorageKey) !== 'off';
  } catch {
    return true;
  }
}

const [areKeysOn, setKeysOn] = createSignal(typeof window === 'undefined' || readSingleKeys());

/** Whether one letter alone does something. It is on until a person switches it off. */
export const singleKeys = areKeysOn;

export function switchSingleKeys(on: boolean) {
  setKeysOn(on);
  try {
    if (on) localStorage.removeItem(singleKeysStorageKey);
    else localStorage.setItem(singleKeysStorageKey, 'off');
  } catch {
    // Storage is closed: the choice lasts for this page only.
  }
}

export function foldGroup(group: AreaGroup, isFolded: boolean) {
  const next = { ...folds(), [group]: isFolded };
  setFolds(next);
  try {
    localStorage.setItem(foldsStorageKey, JSON.stringify(next));
  } catch {
    // Storage is closed: the choice lasts for this page only.
  }
}
