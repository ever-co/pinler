// SPDX-License-Identifier: Apache-2.0
import { type Accessor, createSignal, onSettled } from 'solid-js';

/**
 * The width of an element in whole pixels, and the `ref` that names the element. It is 0 until the element is laid
 * out, and it follows the element when the window or a panel beside it changes.
 */
export function createElementWidth(): [ref: (element: HTMLElement) => void, width: Accessor<number>] {
  const [width, setWidth] = createSignal(0);
  let observer: ResizeObserver | undefined;
  let frame = 0;
  // The new width is taken in the next frame: what it changes on the page must not be measured in the same one.
  function ref(element: HTMLElement) {
    observer?.disconnect();
    observer = new ResizeObserver(([entry]) => {
      if (!entry) return;
      const measured = Math.round(entry.contentRect.width);
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => setWidth(measured));
    });
    observer.observe(element);
  }
  onSettled(() => () => {
    cancelAnimationFrame(frame);
    observer?.disconnect();
  });
  return [ref, width];
}
