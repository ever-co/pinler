// SPDX-License-Identifier: Apache-2.0
// Asking a writing model the workspace connected to write the pitch. A person reads and approves what it wrote.
import { sharedKeys } from '@ever-pinler/contract-feature';
import { ErrorMessage, Field, NativeSelect, ProjectLink } from '@ever-pinler/kit-ui';
import { type ConnectionsProvider, listProviders, type Pitch, writePitch } from '@ever-pinler/runtime-api-client/api';
import { mutation, query } from '@ever-pinler/runtime-data';
import { createSignal, Show } from 'solid-js';
import styles from './mentions.module.css';
import { pitchPath, usePitches } from './pitch-parts.tsx';
import { connectedWriters, isBeingWritten, writingLine } from './pitches.ts';
import own from './pitches.module.css';
import { text } from './texts/texts.ts';

function WritingStatus(props: { pitch: Pitch; writers: readonly ConnectionsProvider[] }) {
  // What a model wrote and a person changed since is that person's text.
  const current = () => {
    const { writing, origin } = props.pitch;
    const isOlder = writing?.state === 'done' && origin !== 'pinler';
    return isOlder ? undefined : writing;
  };
  return (
    <Show when={current()}>
      {(writing) => (
        <Show
          when={writing().state === 'failed'}
          fallback={
            <p class={own.quiet} role={isBeingWritten(writing()) ? 'status' : undefined}>
              {writingLine(writing(), props.writers)}
            </p>
          }
        >
          <p class={own.toFix} role="alert">
            {writingLine(writing(), props.writers)}
          </p>
        </Show>
      )}
    </Show>
  );
}

function WriteForm(props: { project: string; pitch: Pitch; writers: readonly ConnectionsProvider[]; disabled: boolean }) {
  const pitches = usePitches(() => props.project);
  const [choice, setChoice] = createSignal('');
  const write = mutation({
    run: (writerId: string) => writePitch({ path: pitchPath(props.project, props.pitch.id), body: { writerId } }),
    onDone: pitches.keep,
  });
  const chosen = () => props.writers.find(({ id }) => id === choice()) ?? props.writers[0];
  function submit(event: SubmitEvent) {
    event.preventDefault();
    const writer = chosen();
    if (writer) write.start(writer.id);
  }
  return (
    <div class={own.section}>
      <h3>{text('writeForMe')}</h3>
      <p class={own.quiet}>{text('writeForMeNote')}</p>
      <WritingStatus pitch={props.pitch} writers={props.writers} />
      <form class={styles.inline} onSubmit={submit}>
        <Field label={text('writingModel')}>
          {(control) => (
            <NativeSelect
              id={control.id}
              value={chosen()?.id ?? ''}
              choices={props.writers.map(({ id, name }) => ({ value: id, label: name }))}
              onPick={setChoice}
            />
          )}
        </Field>
        <button type="submit" class="quiet" disabled={props.disabled || write.working()}>
          {write.working() ? text('asking') : text('writeForMe')}
        </button>
      </form>
      <ErrorMessage error={write.error()} />
    </div>
  );
}

interface WriteForMeProps {
  project: string;
  base: string;
  pitch: Pitch;
  disabled: boolean;
}

/** Draws nothing until the models are known. Without a connected one it says where to connect it. */
export function WriteForMe(props: WriteForMeProps) {
  const providers = query(() => ({ key: [sharedKeys.providers], read: (signal) => listProviders({ signal }) }));
  const connected = () => connectedWriters(providers.data() ?? []);
  return (
    <Show when={!providers.pending()}>
      <Show
        when={connected().length > 0}
        fallback={
          <div class={own.section}>
            <ErrorMessage error={providers.error()} />
            <p class={own.quiet}>
              {text('canAlsoWrite')}{' '}
              <ProjectLink base={props.base} route="providers#writing-models">
                {text('connectWriter')}
              </ProjectLink>{' '}
              {text('withYourKey')}
            </p>
          </div>
        }
      >
        <WriteForm project={props.project} pitch={props.pitch} writers={connected()} disabled={props.disabled} />
      </Show>
    </Show>
  );
}
