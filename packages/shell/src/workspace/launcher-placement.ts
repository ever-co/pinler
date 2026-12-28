// SPDX-License-Identifier: Apache-2.0
// Where the App Launcher stands, as the person chose in Preferences: in the head of the sidebar (the Ever mark opens
// it), in the top bar (a grid icon), or as a rail of the apps left of the sidebar. Kept per browser under the key every
// Ever app uses. On a narrow screen it is always in the menu. Ported from Ever Platform (`ever-co/platform`,
// `packages/shell/app-shell/src/launcher-placement.ts` at 26429b81).
import { createSignal } from 'solid-js';

export const launcherPlacements = ['sidebar', 'header', 'rail'] as const;
export type LauncherPlacement = (typeof launcherPlacements)[number];

export const placementStorageKey = 'app-switcher-placement';

function isPlacement(value: unknown): value is LauncherPlacement {
  return launcherPlacements.some((placement) => placement === value);
}

function readKept(): LauncherPlacement {
  try {
    const kept = localStorage.getItem(placementStorageKey);
    return isPlacement(kept) ? kept : 'sidebar';
  } catch {
    return 'sidebar';
  }
}

const [chosen, setChosen] = createSignal<LauncherPlacement>(typeof window === 'undefined' ? 'sidebar' : readKept());

export const launcherPlacement = chosen;

export function chooseLauncherPlacement(placement: LauncherPlacement) {
  setChosen(placement);
  try {
    if (placement === 'sidebar') localStorage.removeItem(placementStorageKey);
    else localStorage.setItem(placementStorageKey, placement);
  } catch {
    // Storage is closed: the choice lasts for this page only.
  }
}

/** The place in effect: the one row of a narrow screen has no room for it, and there is none for a rail. */
export function effectivePlacement(placement: LauncherPlacement, wide: boolean): LauncherPlacement {
  return wide ? placement : 'sidebar';
}
