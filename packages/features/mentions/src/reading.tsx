// SPDX-License-Identifier: Apache-2.0
import { displayTime } from '@ever-pinler/runtime-strings';
import { For, Show } from 'solid-js';
import styles from './mentions.module.css';
import { text } from './texts/texts.ts';

/** What the last reading of a page found and when. Draws nothing for a page nobody read yet. */
export function Reading(props: { lines: readonly string[]; checkedAt: string | undefined }) {
  return (
    <Show when={props.checkedAt}>
      {(at) => (
        <div class={styles.lines}>
          <For each={props.lines}>{(line) => <p>{line}</p>}</For>
          <p class={styles.small}>{text('readAt', { time: displayTime(at()) })}</p>
        </div>
      )}
    </Show>
  );
}
