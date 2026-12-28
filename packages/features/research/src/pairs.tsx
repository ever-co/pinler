// SPDX-License-Identifier: Apache-2.0
import { For } from 'solid-js';
import type { Pair } from './findings.ts';
import styles from './research.module.css';

/** Details as labels with their values beside them. */
export function Pairs(props: { pairs: readonly Pair[] }) {
  return (
    <dl class={styles.pairs}>
      <For each={props.pairs}>
        {(pair) => (
          <>
            <dt>{pair.label}</dt>
            <dd>{pair.value}</dd>
          </>
        )}
      </For>
    </dl>
  );
}
