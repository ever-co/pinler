// SPDX-License-Identifier: Apache-2.0
import { Show } from 'solid-js';
import { Facts, Lines, Mark, type RecordProps } from './record.tsx';
import styles from './record.module.css';

/** The head of the page about one record. What others know about it stands under it, any number of facts. */
export function RecordHead(props: RecordProps) {
  return (
    <header class={styles.head} data-record={props.kind}>
      <Mark record={props} />
      <div class={styles.words}>
        <div class={styles.title}>
          <h2>{props.name}</h2>
          {props.state}
        </div>
        <Lines record={props} />
      </div>
      <Show when={props.action}>
        <div class={styles.action}>{props.action}</div>
      </Show>
      <Facts record={props} class={styles.band} />
    </header>
  );
}
