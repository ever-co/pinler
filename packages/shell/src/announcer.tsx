// SPDX-License-Identifier: Apache-2.0
import { useLocation } from '@solidjs/router';
import { createEffect, createSignal } from 'solid-js';
import styles from './announcer.module.css';
import { usePlace } from './place.ts';
import { text } from './texts/texts.ts';

/** Tells screen readers which page opened, by its heading. The first page is read by the browser itself. */
export function Announcer() {
  const location = useLocation();
  const [heading, setHeading] = createSignal('');
  createEffect(
    () => location.pathname,
    () => {
      setHeading(document.querySelector('h1')?.textContent ?? '');
    },
    { defer: true },
  );
  return (
    <p class={styles.announcer} aria-live="polite" aria-atomic="true">
      {heading()}
    </p>
  );
}

/** The title in the browser's tab. Pages of the workspace share the name of the product. */
export function DocumentTitle() {
  const place = usePlace();
  createEffect(
    () => {
      const target = place.target();
      const hasOwnTitle = target?.kind === 'screen' && target.placed.entry.frame !== 'workspace';
      if (hasOwnTitle) return text('pageOfProduct', { page: place.title() });
      return text('product');
    },
    (title) => {
      document.title = title;
    },
  );
  return null;
}
