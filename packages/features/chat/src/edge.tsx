// SPDX-License-Identifier: Apache-2.0
/**
 * The free edge of a docked chat, a window splitter: drag it, or focus it and use the arrow keys (Shift for bigger
 * steps, Home and End for the bounds); a double-click brings back the usual width. While a drag runs the width only
 * shows; it is kept when the drag ends.
 */
import type { PanelPlace } from '@ever-pinler/contract-feature';
import styles from './chat.module.css';
import { growth, PANEL_WIDTH, widestIn, widthForKey } from './place.ts';

function isRightToLeft(element: HTMLElement): boolean {
  return getComputedStyle(element).direction === 'rtl';
}

export function Edge(props: {
  place: PanelPlace;
  width: number;
  label: string;
  /** How to move it, for a screen reader. */
  hint: string;
  controls: string;
  onPreview: (width: number) => void;
  onWidth: (width: number) => void;
}) {
  let drag: { from: number; start: number; grows: number; last: number } | undefined;

  function end(event: PointerEvent & { currentTarget: HTMLElement }) {
    const current = drag;
    if (!current) return;
    drag = undefined;
    event.currentTarget.releasePointerCapture?.(event.pointerId);
    props.onWidth(current.last);
  }

  return (
    // biome-ignore lint/a11y/useSemanticElements: a window splitter that takes the keyboard has no element of its own
    <div
      role="separator"
      tabindex={0}
      aria-orientation="vertical"
      aria-controls={props.controls}
      aria-label={props.label}
      aria-describedby="chat-width-hint"
      aria-valuenow={props.width}
      aria-valuemin={PANEL_WIDTH.min}
      aria-valuemax={typeof window === 'undefined' ? PANEL_WIDTH.max : widestIn(window.innerWidth)}
      title={props.label}
      class={styles.edge}
      data-side={props.place}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.preventDefault();
        event.currentTarget.setPointerCapture?.(event.pointerId);
        const grows = growth(props.place, isRightToLeft(event.currentTarget));
        drag = { from: event.clientX, start: props.width, grows, last: props.width };
      }}
      onPointerMove={(event) => {
        if (!drag) return;
        const wanted = drag.start + (event.clientX - drag.from) * drag.grows;
        drag.last = wanted;
        props.onPreview(wanted);
      }}
      onPointerUp={end}
      onPointerCancel={end}
      onDblClick={() => props.onWidth(PANEL_WIDTH.default)}
      onKeyDown={(event) => {
        const grows = growth(props.place, isRightToLeft(event.currentTarget));
        const widest = widestIn(window.innerWidth);
        const next = widthForKey(event.key, event.shiftKey, grows, props.width, widest);
        if (next === undefined) return;
        event.preventDefault();
        props.onWidth(next);
      }}
    >
      <span class={styles.edgeLine} aria-hidden="true" />
      <span class={styles.grip} aria-hidden="true" />
      <span id="chat-width-hint" class={styles.offscreen}>
        {props.hint}
      </span>
    </div>
  );
}
