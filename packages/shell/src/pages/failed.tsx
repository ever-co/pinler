// SPDX-License-Identifier: Apache-2.0
import { text } from '../texts/texts.ts';
import styles from './notice.module.css';

/** Shown instead of the app when drawing it failed. The button draws it again and the page is not loaded anew. */
export function FailedPage(props: { onRetry: () => void }) {
  return (
    <main id="content" class="center-page">
      <section class={`panel ${styles.notice}`}>
        <h1>{text('failedTitle')}</h1>
        <p>{text('failedHint')}</p>
        <button type="button" onClick={() => props.onRetry()}>
          {text('failedAction')}
        </button>
      </section>
    </main>
  );
}
