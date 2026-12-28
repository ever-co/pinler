// SPDX-License-Identifier: Apache-2.0
import { For, Show } from 'solid-js';
import { text } from '../texts/texts.ts';
import styles from './check-list.module.css';

/** What a check found in a text. A blocking one keeps the text from being approved. */
export interface Finding {
  severity: 'blocking' | 'warning';
  message: string;
}

/** What the checks of a text found, in the order of the server: what to fix, and what is only worth a look. */
export function CheckList(props: { checks: readonly Finding[] }) {
  return (
    <Show when={props.checks.length > 0} fallback={<p class="muted">{text('allChecksPass')}</p>}>
      <ul class={styles.checks}>
        <For each={props.checks}>
          {(check) => (
            <Show when={check.severity === 'blocking'} fallback={<li>{text('worthALook', { message: check.message })}</li>}>
              <li class={styles.toFix}>{text('toFix', { message: check.message })}</li>
            </Show>
          )}
        </For>
      </ul>
    </Show>
  );
}
