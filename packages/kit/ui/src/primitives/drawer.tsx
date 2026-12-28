// SPDX-License-Identifier: Apache-2.0
import * as Parts from '@kobalte/core/dialog';
import type { JSX } from '@solidjs/web';
import { Icon } from '../icon.tsx';
import { createFocusInside } from './focus-inside.ts';
import { opensHere } from './followed.ts';
import { LayerPlace } from './layer-place.ts';
import styles from './primitives.module.css';

export interface DrawerProps {
  /** Names the drawer for screen readers. */
  title: string;
  /** The name of the button with the cross. */
  closeLabel: string;
  /** What stands in the first row, before the cross. */
  head?: JSX.Element;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** It is gone, and the focus is where it was. */
  onClosed?: () => void;
  children: JSX.Element;
}

/**
 * A menu in front of the page, from its left edge and as high as the window, where there is no room for one beside it.
 * The focus stays inside and returns to where it was. A link that is followed closes it, and so do Escape and a press
 * outside.
 */
export function Drawer(props: DrawerProps) {
  let content: HTMLElement | undefined;
  const focus = createFocusInside(() => props.open);
  function giveBack() {
    focus.giveBack();
    props.onClosed?.();
  }
  function closeWhenFollowed(event: MouseEvent) {
    if (opensHere(event, 'a')) props.onOpenChange(false);
  }
  return (
    <Parts.Root open={props.open} onOpenChange={props.onOpenChange}>
      <Parts.Portal>
        <Parts.Overlay class={styles.overlay} />
        <Parts.Content
          ref={(element: HTMLElement) => {
            content = element;
          }}
          class={styles.drawer}
          onOpenAutoFocus={focus.keep}
          onCloseAutoFocus={giveBack}
          onClick={closeWhenFollowed}
        >
          <LayerPlace value={() => content}>
            <Parts.Title class={styles.hiddenTitle}>{props.title}</Parts.Title>
            <div class={styles.drawerTop}>
              {props.head}
              <Parts.CloseButton aria-label={props.closeLabel}>
                <Icon name="x" />
              </Parts.CloseButton>
            </div>
            {props.children}
          </LayerPlace>
        </Parts.Content>
      </Parts.Portal>
    </Parts.Root>
  );
}
