// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, Field, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import { listProspects, type Pitch, preparePitch } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, Show } from 'solid-js';
import { keys } from './keys.ts';
import styles from './mentions.module.css';
import own from './pitches.module.css';
import { prospectName } from './prospects.ts';
import { text } from './texts/texts.ts';

/** The most prospects the server lists on one page. */
const mostChoices = 200;

/** Opens a pitch for a shortlisted prospect. One that already has an open pitch gets that one again. */
export function NewPitch(props: { project: string; onPrepared: (pitch: Pitch) => unknown }) {
  const cache = useCache();
  const [choice, setChoice] = createSignal('');
  const shortlisted = query(() => ({
    key: keys.prospects(props.project, 'pitch-choices'),
    read: (signal) =>
      listProspects({ path: { id: props.project }, query: { state: 'shortlisted', limit: mostChoices, offset: 0 }, signal }),
  }));
  const prepare = mutation({
    run: (prospectId: string) => preparePitch({ path: { id: props.project }, body: { prospectId } }),
    onDone: (prepared) => {
      // Preparing an open pitch again may read its page again, so an open editor reads the pitch again too.
      void cache.invalidate(keys.pitch(props.project, prepared.id));
      return props.onPrepared(prepared);
    },
  });
  const prospects = () => shortlisted.data()?.prospects ?? [];
  const chosen = () => prospects().find(({ id }) => id === choice()) ?? prospects()[0];
  const choices = () => prospects().map((prospect) => ({ value: prospect.id, label: prospectName(prospect) }));
  function submit(event: SubmitEvent) {
    event.preventDefault();
    const prospect = chosen();
    if (prospect) prepare.start(prospect.id);
  }
  return (
    <div class={own.new}>
      <h3>{text('newPitch')}</h3>
      <ErrorMessage error={shortlisted.error()} />
      <Show when={shortlisted.loading()}>
        <LoadingRows label={text('loadingShortlisted')} rows={1} />
      </Show>
      <Show when={shortlisted.data() && prospects().length === 0}>
        <p class={styles.intro}>{text('noneShortlisted')}</p>
      </Show>
      <Show when={chosen()}>
        {(prospect) => (
          <form class={styles.inline} onSubmit={submit}>
            <Field label={text('shortlistedProspect')}>
              {(control) => <NativeSelect id={control.id} value={prospect().id} choices={choices()} onPick={setChoice} />}
            </Field>
            <button type="submit" disabled={prepare.working()}>
              {prepare.working() ? text('preparing') : text('preparePitch')}
            </button>
          </form>
        )}
      </Show>
      <ErrorMessage error={prepare.error()} />
    </div>
  );
}
