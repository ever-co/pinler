// SPDX-License-Identifier: Apache-2.0
import type { JSX } from '@solidjs/web';
import { Icon } from '../icon.tsx';
import styles from './refusal.module.css';

/** What is not allowed, such as "Do not write", with a sign of its own. In a list it is found without reading each row. */
export function Refusal(props: { children: JSX.Element }) {
  return (
    <span class={styles.refusal}>
      <Icon name="x" />
      {props.children}
    </span>
  );
}
