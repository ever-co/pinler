// SPDX-License-Identifier: Apache-2.0
// The way in without an account, below the ways to sign in. Only the server knows whether it is open.
import { Link } from '@ever-pinler/kit-ui';
import { createMemo, Loading, Show } from 'solid-js';
import styles from './identity.module.css';
import { startIsOffered } from './start-visit.ts';
import { text } from './texts/texts.ts';

function Offer() {
  const offered = createMemo(startIsOffered);
  return (
    <Show when={offered()}>
      <div class={styles.start}>
        <Link class="button-link" href="/start">
          {text('startWithoutAccount')}
        </Link>
        <p>{text('signUpLater')}</p>
      </div>
    </Show>
  );
}

/** Start without an account, where this installation offers it. */
export function StartOffer() {
  return (
    <Loading fallback={null}>
      <Offer />
    </Loading>
  );
}
