// SPDX-License-Identifier: Apache-2.0
// When a thread that waits for an answer gets a follow-up, and how many it gets at most.
import { ErrorMessage, Field, LoadingRows } from '@ever-pinler/kit-ui';
import { type FollowUpSettings, getFollowUpSettings, saveFollowUpSettings } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, Show, untrack } from 'solid-js';
import { keys } from './keys.ts';
import styles from './mentions.module.css';
import { followUpLimits, followUpSettingsLine } from './outreach.ts';
import { Notice } from './parts.tsx';
import { text } from './texts/texts.ts';

function NumberField(props: { label: string; value: string; min: number; max: number; onValue: (value: string) => void }) {
  return (
    <Field label={props.label}>
      {(control) => (
        <input
          id={control.id}
          type="number"
          required
          min={props.min}
          max={props.max}
          value={props.value}
          onInput={(event) => props.onValue(event.currentTarget.value)}
        />
      )}
    </Field>
  );
}

function FollowUpForm(props: { project: string; saved: FollowUpSettings }) {
  const cache = useCache();
  const [days, setDays] = createSignal(untrack(() => String(props.saved.days)));
  const [limit, setLimit] = createSignal(untrack(() => String(props.saved.limit)));
  const save = mutation({
    run: () => saveFollowUpSettings({ path: { id: props.project }, body: { days: Number(days()), limit: Number(limit()) } }),
    onDone: (saved) => {
      cache.write(keys.followUps(props.project), saved);
      // What is due follows from these settings, in the list and in the thread in view.
      void cache.invalidate(keys.threads(props.project));
      return cache.invalidate(keys.thread(props.project));
    },
  });
  function change(set: (value: string) => void, value: string) {
    set(value);
    save.reset();
  }
  function submit(event: SubmitEvent) {
    event.preventDefault();
    save.start();
  }
  const outcome = () => {
    const answer = save.answer();
    return answer ? text('followUpsSaved', { settings: followUpSettingsLine(answer) }) : undefined;
  };
  return (
    <form class={styles.form} onSubmit={submit}>
      <div class={styles.halves}>
        <NumberField
          label={text('daysWithoutAnswer')}
          value={days()}
          min={followUpLimits.minDays}
          max={followUpLimits.maxDays}
          onValue={(value) => change(setDays, value)}
        />
        <NumberField
          label={text('followUpsPerThread')}
          value={limit()}
          min={0}
          max={followUpLimits.maxFollowUps}
          onValue={(value) => change(setLimit, value)}
        />
      </div>
      <p class={styles.help}>{text('followUpsNote')}</p>
      <Notice words={outcome()} />
      <ErrorMessage error={save.error()} />
      <div class={styles.actions}>
        <button type="submit" disabled={save.working()}>
          {save.working() ? text('saving') : text('saveFollowUps')}
        </button>
      </div>
    </form>
  );
}

export function FollowUps(props: { project: string }) {
  const settings = query(() => ({
    key: keys.followUps(props.project),
    read: (signal) => getFollowUpSettings({ path: { id: props.project }, signal }),
  }));
  return (
    <div class={styles.narrow}>
      <ErrorMessage error={settings.error()} />
      <Show when={settings.loading()}>
        <LoadingRows label={text('loadingFollowUps')} rows={2} />
      </Show>
      <Show when={settings.data()}>{(saved) => <FollowUpForm project={props.project} saved={saved()} />}</Show>
    </div>
  );
}
