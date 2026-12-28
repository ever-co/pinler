// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { getVisibilityStatus, pauseVisibility, resumeVisibility } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { Show } from 'solid-js';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const moment = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' });

/** Whether the project is tracked or paused, and the button that turns it. A pause keeps everything and can be ended at
 * any time, so it asks nothing back. */
export function Tracking(props: { project: string }) {
  const cache = useCache();
  const key = () => ['visibility', 'status', props.project];
  const status = query(() => ({
    key: key(),
    read: (signal) => getVisibilityStatus({ path: { id: props.project }, signal }),
  }));
  const refresh = () => cache.invalidate(key());
  const pause = mutation({ run: () => pauseVisibility({ path: { id: props.project } }), onSettled: refresh });
  const resume = mutation({ run: () => resumeVisibility({ path: { id: props.project } }), onSettled: refresh });
  return (
    <section class="panel" aria-labelledby="visibility-tracking">
      <h2 id="visibility-tracking" class={styles.heading}>
        {text('tracking')}
      </h2>
      <ErrorMessage error={status.error()} />
      <Show when={status.data()} fallback={<LoadingRows label={text('trackingLoading')} rows={2} />}>
        {(found) => (
          <div class={styles.tracking}>
            <Show
              when={found().pausedAt}
              fallback={
                <>
                  <p>{text('trackingOn')}</p>
                  <p class={styles.hint}>{text('pauseNote')}</p>
                  <button type="button" class="quiet" disabled={pause.working()} onClick={() => pause.start()}>
                    {pause.working() ? text('pausing') : text('pauseTracking')}
                  </button>
                </>
              }
            >
              {(since) => (
                <>
                  <p>{text('trackingPaused', { time: moment.format(new Date(since())) })}</p>
                  <p class={styles.hint}>{text('resumeNote')}</p>
                  <button type="button" class="primary" disabled={resume.working()} onClick={() => resume.start()}>
                    {resume.working() ? text('resuming') : text('resumeTracking')}
                  </button>
                </>
              )}
            </Show>
            <ErrorMessage error={pause.error() ?? resume.error()} />
          </div>
        )}
      </Show>
    </section>
  );
}
