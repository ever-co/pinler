// SPDX-License-Identifier: Apache-2.0
import type { JSX } from '@solidjs/web';
import { Show } from 'solid-js';
import { Facts, Lines, Mark, Name, type RecordProps } from './record.tsx';
import styles from './record.module.css';
import { declareRow } from './row-keys.ts';

/** A list of records, one row each. The places for facts stand in the same columns from the first row to the last. */
export function RecordRows(props: { label: string; children: JSX.Element }) {
  return (
    <div class={styles.room}>
      <ul class={styles.rows} aria-label={props.label}>
        {props.children}
      </ul>
    </div>
  );
}

/** One record in a list, drawn the same whichever part shows it. */
export function RecordRow(props: RecordProps) {
  return (
    <li ref={(row) => declareRow(row, () => ({}))} class={styles.row} data-record={props.kind}>
      <Mark record={props} />
      <div class={styles.words}>
        <p class={styles.title}>
          <Name record={props} />
          {props.state}
        </p>
        <Lines record={props} />
      </div>
      <Facts record={props} class={styles.places} />
      <Show when={props.action}>
        <div class={styles.action}>{props.action}</div>
      </Show>
    </li>
  );
}
