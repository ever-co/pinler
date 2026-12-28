// SPDX-License-Identifier: Apache-2.0
// Who the pitches of a project are from. These lines end every pitch.
import { ErrorMessage, Field, LoadingRows } from '@ever-pinler/kit-ui';
import { getOutreachSender, type OutreachSenderSettings, saveOutreachSender } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, Show, untrack } from 'solid-js';
import { keys } from './keys.ts';
import styles from './mentions.module.css';
import { Notice } from './parts.tsx';
import { usePitches } from './pitch-parts.tsx';
import { pitchLimits, type SenderFields, senderFields, senderInput, senderSavedLine } from './pitches.ts';
import { text } from './texts/texts.ts';

function SenderForm(props: { project: string; saved: OutreachSenderSettings }) {
  const cache = useCache();
  const pitches = usePitches(() => props.project);
  const [fields, setFields] = createSignal<SenderFields>(untrack(() => senderFields(props.saved)));
  const save = mutation({
    run: () => saveOutreachSender({ path: { id: props.project }, body: senderInput(fields()) }),
    onDone: ({ sender, defaultOptOut }) => {
      cache.write(keys.sender(props.project), { sender, defaultOptOut });
      // Every open pitch has the new footer, so a pitch in view is read again too.
      void cache.invalidate(keys.pitch(props.project));
      return pitches.refresh();
    },
  });
  function change(name: keyof SenderFields, value: string) {
    setFields((current) => ({ ...current, [name]: value }));
    save.reset();
  }
  function submit(event: SubmitEvent) {
    event.preventDefault();
    save.start();
  }
  const outcome = () => {
    const answer = save.answer();
    return answer ? senderSavedLine(answer.pitchesUpdated) : undefined;
  };
  return (
    <form class={styles.form} onSubmit={submit}>
      <div class={styles.halves}>
        <Field label={text('yourName')}>
          {(control) => (
            <input
              id={control.id}
              value={fields().name}
              required
              maxlength={pitchLimits.senderName}
              placeholder={text('yourNameExample')}
              onInput={(event) => change('name', event.currentTarget.value)}
            />
          )}
        </Field>
        <Field label={text('company')}>
          {(control) => (
            <input
              id={control.id}
              value={fields().company}
              maxlength={pitchLimits.company}
              placeholder={text('companyExample')}
              onInput={(event) => change('company', event.currentTarget.value)}
            />
          )}
        </Field>
      </div>
      <Field label={text('postalAddress')}>
        {(control) => (
          <input
            id={control.id}
            value={fields().postalAddress}
            maxlength={pitchLimits.postalAddress}
            placeholder={text('postalAddressExample')}
            onInput={(event) => change('postalAddress', event.currentTarget.value)}
          />
        )}
      </Field>
      <Field label={text('optOut')} help={text('senderNote')}>
        {(control) => (
          <textarea
            id={control.id}
            class={styles.prose}
            rows={2}
            value={fields().optOut}
            maxlength={pitchLimits.optOut}
            aria-describedby={control.describedBy}
            onInput={(event) => change('optOut', event.currentTarget.value)}
          />
        )}
      </Field>
      <Notice words={outcome()} />
      <ErrorMessage error={save.error()} />
      <div class={styles.actions}>
        <button type="submit" disabled={save.working()}>
          {save.working() ? text('saving') : text('saveSender')}
        </button>
      </div>
    </form>
  );
}

export function Sender(props: { project: string }) {
  const settings = query(() => ({
    key: keys.sender(props.project),
    read: (signal) => getOutreachSender({ path: { id: props.project }, signal }),
  }));
  return (
    <div class={styles.narrow}>
      <ErrorMessage error={settings.error()} />
      <Show when={settings.loading()}>
        <LoadingRows label={text('loadingSender')} rows={3} />
      </Show>
      <Show when={settings.data()}>{(saved) => <SenderForm project={props.project} saved={saved()} />}</Show>
    </div>
  );
}
