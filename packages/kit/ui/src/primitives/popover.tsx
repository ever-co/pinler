// SPDX-License-Identifier: Apache-2.0
import * as Parts from '@kobalte/core/popover';
import type { JSX } from '@solidjs/web';
import { Show } from 'solid-js';
import { Icon } from '../icon.tsx';
import styles from './primitives.module.css';

export interface PopoverProps {
  /** The name of the button that opens it. */
  label: string;
  /** How many choices inside are in use, shown beside the name. */
  count?: number;
  /** The heading inside, which also names the layer for screen readers. */
  title: string;
  children: JSX.Element;
}

/** A button that opens a small layer of settings beside it. The page stays usable, and Escape closes the layer. */
export function Popover(props: PopoverProps) {
  return (
    <Parts.Root modal={false} placement="bottom-start" gutter={4}>
      <Parts.Trigger class={styles.popoverButton}>
        {props.label}
        <Show when={props.count}>{(count) => <span class={styles.count}>{count()}</span>}</Show>
      </Parts.Trigger>
      <Parts.Portal>
        <Parts.Content class={[styles.layer, styles.popover]}>
          <div class={styles.popoverTop}>
            <Parts.Title class={styles.popoverTitle}>{props.title}</Parts.Title>
            <Parts.CloseButton class={styles.popoverClose} aria-label={props.title}>
              <Icon name="x" />
            </Parts.CloseButton>
          </div>
          {props.children}
        </Parts.Content>
      </Parts.Portal>
    </Parts.Root>
  );
}
