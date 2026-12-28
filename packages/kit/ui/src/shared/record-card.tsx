// SPDX-License-Identifier: Apache-2.0
import type { JSX } from '@solidjs/web';
import { Show } from 'solid-js';
import { Facts, Lines, Mark, Name, type RecordProps } from './record.tsx';
import styles from './record.module.css';

/** Records side by side, as many as there is room for. */
export function RecordCards(props: { label: string; children: JSX.Element }) {
  return (
    <ul class={styles.cards} aria-label={props.label}>
      {props.children}
    </ul>
  );
}

/** One record on a card of its own. */
export function RecordCard(props: RecordProps) {
  return (
    <li class={styles.card} data-record={props.kind}>
      <div class={styles.top}>
        <Mark record={props} />
        <div class={styles.words}>
          <h3 class={styles.title}>
            <Name record={props} />
          </h3>
          {props.state}
        </div>
      </div>
      <div class={styles.words}>
        <Lines record={props} />
      </div>
      <Facts record={props} class={styles.pairs} />
      <Show when={props.action}>
        <div class={styles.action}>{props.action}</div>
      </Show>
    </li>
  );
}
