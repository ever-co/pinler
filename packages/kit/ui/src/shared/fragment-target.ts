// SPDX-License-Identifier: Apache-2.0
import { createEffect } from 'solid-js';

/**
 * Goes to the element named after `#` once the content is there. The browser's own jump comes too early for content
 * that arrives later. It happens once per address, so a later change of the list never pulls the page back.
 */
export function useFragmentTarget(prefix: string, ready: () => unknown): void {
  let opened = '';
  createEffect(ready, (isReady) => {
    if (!isReady) return undefined;
    // A page whose content is there already is drawn before the browser has its address.
    const frame = requestAnimationFrame(() => {
      const id = window.location.hash.slice(1);
      const isWanted = id.startsWith(prefix) && id !== opened;
      const target = isWanted ? document.getElementById(id) : null;
      if (!target) return;
      opened = id;
      target.scrollIntoView({ block: 'center' });
      target.focus({ preventScroll: true });
    });
    return () => cancelAnimationFrame(frame);
  });
}
