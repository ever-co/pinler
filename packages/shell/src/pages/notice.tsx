// SPDX-License-Identifier: Apache-2.0
import { type PageStateName, ProductLogo } from '@ever-pinler/kit-ui';
import type { JSX } from '@solidjs/web';
import styles from './notice.module.css';

/** A page that only says something, with the way on below it. */
export function Notice(props: { title: string; hint: string; state?: PageStateName; children: JSX.Element }) {
  return (
    <main id="content" class="center-page">
      <section class={`panel ${styles.notice}`} data-state={props.state}>
        <ProductLogo />
        <h1>{props.title}</h1>
        <p>{props.hint}</p>
        {props.children}
      </section>
    </main>
  );
}
