// SPDX-License-Identifier: Apache-2.0
// The link that lets someone outside the workspace read the report: made for a while, shown once, stopped any time.
import { ErrorMessage, IssuedToken } from '@ever-pinler/kit-ui';
import {
  getSubmissionReportShare,
  type IssuedSubmissionReportShare,
  revokeSubmissionReportShare,
  shareSubmissionReport,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { defaultShareLifetime, displayDate, reportShareLink, shareLifetimes } from './labels.ts';
import { keyOf } from './parts.tsx';
import styles from './submissions.module.css';
import { text } from './texts/texts.ts';

export function ShareReport(props: { project: string }) {
  const cache = useCache();
  const key = () => keyOf(props.project, 'report-share');
  const [issued, setIssued] = createSignal<IssuedSubmissionReportShare | null>(null);
  const status = query(() => ({
    key: key(),
    read: (signal) => getSubmissionReportShare({ path: { id: props.project }, signal }),
  }));
  const create = mutation({
    run: (hours: number) => shareSubmissionReport({ path: { id: props.project }, body: { hours } }),
    onDone: (link) => {
      setIssued(link);
      cache.write(key(), { shared: true, expiresAt: link.expiresAt });
    },
  });
  const stop = mutation({
    run: () => revokeSubmissionReportShare({ path: { id: props.project } }),
    onDone: (share) => {
      setIssued(null);
      cache.write(key(), share);
    },
  });
  const live = () => status.data()?.shared ?? false;
  const unseenUntil = () => (live() && !issued() ? status.data()?.expiresAt : null);
  const submit = (event: SubmitEvent & { currentTarget: HTMLFormElement }) => {
    event.preventDefault();
    create.start(Number(new FormData(event.currentTarget).get('hours')));
  };
  return (
    <div class={`${styles.draft} ${styles.share}`}>
      <p class="muted">{text('shareNote')}</p>
      <ErrorMessage error={status.error() ?? create.error() ?? stop.error()} />
      <Show when={status.loading()}>
        <p role="status">{text('checkingLink')}</p>
      </Show>
      <Show when={issued()}>
        {(link) => (
          <>
            <IssuedToken label={text('sharedLink')} value={reportShareLink(window.location.origin, props.project, link().token)} />
            <p class="muted">{text('issuedUntil', { day: displayDate(link().expiresAt) })}</p>
          </>
        )}
      </Show>
      <Show when={unseenUntil()}>{(until) => <p class="muted">{text('liveUntil', { day: displayDate(until()) })}</p>}</Show>
      <form class={`${styles.record} ${styles.lifetime}`} onSubmit={submit}>
        <label>
          {text('linkWorksFor')}
          <select name="hours">
            <For each={shareLifetimes}>
              {(hours) => (
                <option value={hours} selected={hours === defaultShareLifetime}>
                  {text(`lifetime.${hours}`)}
                </option>
              )}
            </For>
          </select>
        </label>
        <div class={`actions ${styles.actions}`}>
          <button type="submit" disabled={create.working()}>
            {live() ? text('createNewLink') : text('createLink')}
          </button>
          <Show when={live()}>
            <button type="button" disabled={stop.working()} onClick={() => stop.start()}>
              {text('stopSharing')}
            </button>
          </Show>
        </div>
      </form>
    </div>
  );
}
