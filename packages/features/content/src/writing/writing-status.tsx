// SPDX-License-Identifier: Apache-2.0
import { sharedKeys } from '@ever-pinler/contract-feature';
import { type ContentQueue, listProviders } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { Show } from 'solid-js';
import styles from '../content.module.css';
import { connectedWriters, writingLine } from '../lib/writing.ts';

type Job = NonNullable<ContentQueue['items'][number]['writing']>;

function JobLine(props: { job: Job }) {
  const providers = query(() => ({ key: [sharedKeys.providers], read: (signal) => listProviders({ signal }) }));
  const line = () => writingLine(props.job, connectedWriters(providers.data() ?? []));
  return (
    <Show
      when={props.job.state === 'failed'}
      fallback={
        <p class={styles.facts} role="status">
          {line()}
        </p>
      }
    >
      <p class={`${styles.facts} ${styles.held}`}>
        {line()} {props.job.error}
      </p>
    </Show>
  );
}

/** The queued headline's own line: how far its writing got, and the reason when the last attempt failed. */
export function WritingStatus(props: { job: Job | null }) {
  const current = () => (props.job?.state === 'done' ? undefined : props.job);
  return <Show when={current()}>{(job) => <JobLine job={job()} />}</Show>;
}
