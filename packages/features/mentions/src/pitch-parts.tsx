// SPDX-License-Identifier: Apache-2.0
// What several views of a pitch share: its text as a letter, its footer, its checks, and what a change marks as old.
import type { Pitch, PitchCheck, PitchDetail } from '@ever-pinler/runtime-api-client/api';
import { useCache } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { keys } from './keys.ts';
import styles from './pitches.module.css';
import { text } from './texts/texts.ts';

/** The part of the editor a person goes on with after a change. */
export type Landing = 'row' | 'contacts' | 'checks' | 'sending';

/** Hears of a pitch that changed, and where in its editor the person goes on. */
export type Changed = (pitch: Pitch, landing?: Landing) => unknown;

export const pitchPath = (project: string, pitch: string) => ({ id: project, pitchId: pitch });

/** What to do with what was read once a pitch changed. */
export function usePitches(project: () => string) {
  const cache = useCache();
  return {
    /** A change answers without what only the reading of one pitch tells, which stays as it was. */
    keep(saved: Pitch) {
      cache.write<PitchDetail>(keys.pitch(project(), saved.id), (current) => ({ pageText: null, ...current, ...saved }));
    },
    /** A pitch opens a thread, follows it up or ends it, so the threads are read again with the pitches. */
    refresh() {
      void cache.invalidate(keys.threads(project()));
      void cache.invalidate(keys.thread(project()));
      return cache.invalidate(keys.pitches(project()));
    },
  };
}

/** An e-mail as it goes out: whom it is to, its subject, and every word of it. */
export function Letter(props: { to: string; subject: string; body: string }) {
  return (
    <div class={styles.letter}>
      <dl class={styles.envelope}>
        <dt>{text('to')}</dt>
        <dd>{props.to}</dd>
        <dt>{text('subject')}</dt>
        <dd>{props.subject}</dd>
      </dl>
      <p class={styles.words}>{props.body}</p>
    </div>
  );
}

/** The lines about the sender that end the pitch. */
export function Footer(props: { footer: string }) {
  return (
    <Show when={props.footer} fallback={<p class={styles.quiet}>{text('noFooter')}</p>}>
      <div class={styles.footer}>
        <span class={styles.small}>{text('footer')}</span>
        <p class={styles.words}>{props.footer}</p>
      </div>
    </Show>
  );
}

/** What the checks of a pitch found. Only the ones to fix keep it from being approved. */
export function Checks(props: { checks: readonly PitchCheck[] }) {
  return (
    <Show when={props.checks.length > 0} fallback={<p class={styles.quiet}>{text('allChecksPass')}</p>}>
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
