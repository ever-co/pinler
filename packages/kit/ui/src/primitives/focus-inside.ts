// SPDX-License-Identifier: Apache-2.0
import { createEffect } from 'solid-js';

/** Keeps the focus in what opens in front of the page, and gives it back to where it was. */
export function createFocusInside(isOpen: () => boolean) {
  let opener: Element | null = null;

  createEffect(isOpen, (open) => {
    if (open) opener = document.activeElement;
  });
  return {
    // The library moves the focus to the first control a moment after it shows. Whoever is in a field by then would lose
    // it, with what they type next.
    keep(event: Event) {
      const content = event.currentTarget as HTMLElement;
      if (content.contains(document.activeElement)) event.preventDefault();
    },
    // The library gives the focus back only to a trigger of its own, and these are opened from outside.
    giveBack() {
      if (opener instanceof HTMLElement) opener.focus({ preventScroll: true });
      opener = null;
    },
  };
}
