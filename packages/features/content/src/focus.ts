// SPDX-License-Identifier: Apache-2.0
import { onSettled } from 'solid-js';

/**
 * Puts the focus on the element it is given once that stands on the page. For a form a person just opened, and for the
 * button that comes back when it closes: without it the next key would start at the top of the page.
 */
export function focusWhenShown(wanted: () => boolean = () => true) {
  let element: HTMLElement | undefined;
  onSettled(() => {
    if (wanted()) element?.focus();
  });
  return (created: HTMLElement) => {
    element = created;
  };
}
