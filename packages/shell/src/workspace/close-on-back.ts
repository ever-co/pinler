// SPDX-License-Identifier: Apache-2.0
import { useBeforeLeave, useNavigate } from '@solidjs/router';
import { createEffect, onSettled } from 'solid-js';

/**
 * "Back" closes what lies over the page and stays on the page, as people close a menu on a phone. A browser goes back
 * only to an entry of its history, so one with the same address stands there while the layer is open. A page that is
 * opened from the layer takes the place of this entry, and it goes when the layer closes in another way.
 *
 * Whatever loads a page anew from the layer goes through `closeThen`: a step back that is still on its way would end
 * the load, and the person would stay where they were.
 */
export function closeOnBack(isOpen: () => boolean, close: () => void) {
  const navigate = useNavigate();
  let hasEntry = false;
  let afterStep: (() => void) | undefined;

  function takeBack() {
    if (!hasEntry) return;
    hasEntry = false;
    window.history.back();
  }
  createEffect(isOpen, (open) => {
    if (!open) {
      // A link closes the layer before the router follows it, so the entry waits for what the same press does next.
      const later = setTimeout(takeBack);
      return () => clearTimeout(later);
    }
    if (hasEntry) return;
    // Without a state, so that the router counts it as a step of its own.
    window.history.pushState(null, '');
    hasEntry = true;
  });
  useBeforeLeave((leaving) => {
    const { pathname, search, hash } = window.location;
    if (!hasEntry || typeof leaving.to === 'number' || leaving.to === pathname + search + hash) return;
    hasEntry = false;
    leaving.preventDefault();
    navigate(leaving.to, { ...leaving.options, replace: true, resolve: false });
  });
  onSettled(() => {
    function onBack() {
      const next = afterStep;
      afterStep = undefined;
      if (hasEntry) {
        hasEntry = false;
        close();
      }
      next?.();
    }
    window.addEventListener('popstate', onBack);
    return () => {
      window.removeEventListener('popstate', onBack);
      takeBack();
    };
  });
  return {
    /** Closes the layer, and does the next thing once the history stands where it stood before the layer. */
    closeThen(next: () => void) {
      const isBehind = hasEntry;
      if (isBehind) afterStep = next;
      close();
      if (!isBehind) next();
    },
  };
}
