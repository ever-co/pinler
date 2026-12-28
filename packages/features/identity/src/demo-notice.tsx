// SPDX-License-Identifier: Apache-2.0
// Above every page of the public demo: whose view this is, that its data is invented, and the way to a workspace of
// one's own.
import { useFrame } from '@ever-pinler/contract-feature/view';
import { Show } from 'solid-js';
import styles from './banner.module.css';
import { text } from './texts/texts.ts';

/** How often the data is replaced, in words. */
const resetEvery = (hours: number) => (hours === 1 ? text('demoHour') : text('demoHours', { hours: String(hours) }));

/** The role somebody tries. Choosing another one signs out, because the sign-in card offers them. */
export default function DemoNotice() {
  const frame = useFrame();
  return (
    <Show when={frame.boot().demo}>
      {(demo) => (
        <section class={styles.banner} aria-label={text('demoLabel')}>
          <p>
            <strong>{text('demoLead')}</strong>{' '}
            {text('demoInvented', { role: demo().role, time: resetEvery(demo().resetHours) })}
          </p>
          <div class={styles.actions}>
            <a class="button-link" href={demo().signUpUrl}>
              {text('createWorkspace')}
            </a>
            <button type="button" class="text-button" onClick={() => frame.signOut()}>
              {text('switchRole')}
            </button>
          </div>
        </section>
      )}
    </Show>
  );
}
