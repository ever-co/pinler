// SPDX-License-Identifier: Apache-2.0
import * as Parts from '@kobalte/core/popover';
import type { JSX } from '@solidjs/web';
import { createSignal, useContext } from 'solid-js';
import { opensHere } from './followed.ts';
import { LayerPlace } from './layer-place.ts';
import styles from './primitives.module.css';

export interface LinkLayerProps {
  /** Names the layer for screen readers. The button is named by what it shows. */
  label: string;
  /** What the button shows, with words among it. */
  trigger: JSX.Element;
  triggerClass?: string;
  placement?: 'bottom-end' | 'top-start';
  /** Something inside closed it, and its button has the focus again. The time to open what gives the focus back to it. */
  onClosed?: () => void;
  children: JSX.Element;
}

/** A button that opens links, a few settings and buttons over the page. Its links are links, with the keys of links. One
 * that is pressed closes it, and so do Escape and a press outside. */
export function LinkLayer(props: LinkLayerProps) {
  const place = useContext(LayerPlace);
  let opener: HTMLElement | undefined;
  let leftForAnotherPlace = false;
  const [open, setOpen] = createSignal(false);

  function giveBack() {
    opener?.focus({ preventScroll: true });
    props.onClosed?.();
  }
  // The library gives the focus back only for layers that block the page, and this one leaves the page usable.
  function change(next: boolean) {
    setOpen(next);
    const closedFromInside = !next && !leftForAnotherPlace;
    leftForAnotherPlace = false;
    if (closedFromInside) requestAnimationFrame(giveBack);
  }
  function closeWhenFollowed(event: MouseEvent) {
    if (opensHere(event, 'a, button')) change(false);
  }
  return (
    <Parts.Root modal={false} placement={props.placement ?? 'bottom-end'} gutter={4} open={open()} onOpenChange={change}>
      <Parts.Trigger
        ref={(element: HTMLElement) => {
          opener = element;
        }}
        class={props.triggerClass}
      >
        {props.trigger}
      </Parts.Trigger>
      <Parts.Portal mount={place()}>
        <Parts.Content
          class={[styles.layer, styles.links]}
          aria-label={props.label}
          onClick={closeWhenFollowed}
          onInteractOutside={() => {
            leftForAnotherPlace = true;
          }}
        >
          {props.children}
        </Parts.Content>
      </Parts.Portal>
    </Parts.Root>
  );
}
