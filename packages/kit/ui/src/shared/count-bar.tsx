// SPDX-License-Identifier: Apache-2.0
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { Show } from 'solid-js';
import { text } from '../texts/texts.ts';
import styles from './count-bar.module.css';

export interface CountBarProps {
  done: number;
  of: number;
  /** What is counted: "people have it". */
  what?: string;
}

/** A count that moves, such as "231 of 2,316". The bar shows the same once more, so a screen reader leaves it out. */
export function CountBar(props: CountBarProps) {
  const number = (value: number) => inBrowserLanguage.number(value);
  return (
    <div class={styles.count}>
      <p class={styles.words}>
        <strong>{text('countOf', { done: number(props.done), of: number(props.of) })}</strong>
        <Show when={props.what}> {props.what}</Show>
      </p>
      <progress class={styles.bar} max={Math.max(props.of, 1)} value={props.done} aria-hidden="true" />
    </div>
  );
}
