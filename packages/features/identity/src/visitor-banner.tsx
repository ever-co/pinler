// SPDX-License-Identifier: Apache-2.0
// Above every page of a person who works without an account, so they sign up before their workspace ends.
import { useFrame } from '@ever-pinler/contract-feature/view';
import { Show } from 'solid-js';
import styles from './banner.module.css';
import { text } from './texts/texts.ts';
import { keptFor } from './visitor-days.ts';

/** How long the workspace is kept, and the ways to keep it. */
export default function VisitorBanner() {
  const frame = useFrame();
  return (
    <Show when={frame.boot().visitor}>
      {(visitor) => (
        <section class={styles.banner} aria-label={text('visitorLabel')}>
          <p>
            <strong>{text('visitorLead')}</strong> {text('visitorKept', { kept: keptFor(visitor().expiresAt) })}
          </p>
          <div class={styles.actions}>
            <a class="button-link" href="/account/sign-in?mode=signup">
              {text('signUp')}
            </a>
            <a class="text-link" href="/account/sign-in?provider=ever-id">
              {text('submitSignIn')}
            </a>
          </div>
        </section>
      )}
    </Show>
  );
}
