// SPDX-License-Identifier: Apache-2.0
import * as Parts from '@kobalte/core/dialog';
import type { JSX } from '@solidjs/web';
import { Show } from 'solid-js';
import { Icon } from '../icon.tsx';
import { createFocusInside } from './focus-inside.ts';
import styles from './primitives.module.css';

export interface DialogProps {
  /** The heading, which also names the dialog for screen readers. */
  title: string;
  description?: string;
  /** The name of the button with the cross. */
  closeLabel: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** A search: near the top of the window, its heading only for screen readers, its field the whole width. */
  search?: boolean;
  children: JSX.Element;
}

/** A question or a short task in front of the page. The focus stays inside and returns to where it was. */
export function Dialog(props: DialogProps) {
  const focus = createFocusInside(() => props.open);
  return (
    <Parts.Root open={props.open} onOpenChange={props.onOpenChange}>
      <Parts.Portal>
        <Parts.Overlay class={styles.overlay} />
        <Parts.Content
          class={props.search ? `${styles.dialog} ${styles.searchDialog}` : styles.dialog}
          onOpenAutoFocus={focus.keep}
          onCloseAutoFocus={focus.giveBack}
        >
          <div class={styles.dialogTop}>
            <div class={props.search ? styles.hiddenTitle : undefined}>
              <Parts.Title>{props.title}</Parts.Title>
              <Show when={props.description}>
                <Parts.Description>{props.description}</Parts.Description>
              </Show>
            </div>
            <Parts.CloseButton aria-label={props.closeLabel}>
              <Icon name="x" />
            </Parts.CloseButton>
          </div>
          <div>{props.children}</div>
        </Parts.Content>
      </Parts.Portal>
    </Parts.Root>
  );
}
