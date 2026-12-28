// SPDX-License-Identifier: Apache-2.0
import type { SubmissionDetail } from '@ever-pinler/runtime-api-client/api';
import { Show } from 'solid-js';
import { fillBookmark, fillValues } from './fill.ts';
import { fillSaid } from './labels.ts';
import { readProfile } from './parts.tsx';
import styles from './submissions.module.css';
import { text } from './texts/texts.ts';

/**
 * The bookmark that fills the destination's form with the words of the entry and stops there. The person drags it to
 * the bookmarks bar, clicks it on the form, checks every field and sends the form. Clicked here, it does nothing.
 */
export function FormFiller(props: { project: string; item: SubmissionDetail }) {
  const profile = readProfile(() => props.project);
  const destination = () => props.item.destination?.name ?? props.item.destinationId;
  const values = () => fillValues(props.item.change, profile.data() ?? undefined);
  const bookmark = () => fillBookmark(values(), fillSaid(values().length));
  return (
    <Show when={values().length > 0}>
      <div>
        <p class={styles.muted}>{text('fillNote', { destination: destination() })}</p>
        <a class={styles.fillLink} href={bookmark()} onClick={(event) => event.preventDefault()}>
          {text('fillLink', { destination: destination() })}
        </a>
      </div>
    </Show>
  );
}
