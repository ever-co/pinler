// SPDX-License-Identifier: Apache-2.0
import { text } from '../texts/texts.ts';
import styles from './elsewhere.module.css';

/** Stands in view until the page is loaded again, because a form that is filled in here cannot be saved. */
export function ElsewhereNotice() {
  return (
    <div role="alert" class={styles.elsewhere}>
      <p>
        <strong>{text('elsewhere')}</strong> {text('elsewhereHint')}
      </p>
      <button type="button" class="primary" onClick={() => window.location.reload()}>
        {text('loadAgain')}
      </button>
    </div>
  );
}
