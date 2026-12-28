// SPDX-License-Identifier: Apache-2.0
// The writing models of the workspace: which are connected, and the one a person picked.
import { sharedKeys } from '@ever-pinler/contract-feature';
import { ErrorMessage, Field, NativeSelect, ProjectLink } from '@ever-pinler/kit-ui';
import { listProviders } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { createSignal, Show } from 'solid-js';
import { connectedWriters } from '../lib/writing.ts';
import { text } from '../texts/texts.ts';

/** The connected models and the one chosen: the first until the person picks another. */
export function writerChoice() {
  const providers = query(() => ({ key: [sharedKeys.providers], read: (signal) => listProviders({ signal }) }));
  const [choice, setChoice] = createSignal('');
  const connected = () => connectedWriters(providers.data() ?? []);
  const chosen = () => connected().find(({ id }) => id === choice()) ?? connected()[0];
  return { connected, chosen, choose: setChoice, pending: providers.pending, error: providers.error };
}

type Writers = ReturnType<typeof writerChoice>;

/** With one connected model there is nothing to choose. */
export function WriterPicker(props: { writers: Writers; disabled: boolean }) {
  return (
    <Show when={props.writers.connected().length > 1}>
      <Field label={text('writingModel')}>
        {(control) => (
          <NativeSelect
            id={control.id}
            value={props.writers.chosen()?.id ?? ''}
            choices={props.writers.connected().map(({ id, name }) => ({ value: id, label: name }))}
            disabled={props.disabled}
            onPick={props.writers.choose}
          />
        )}
      </Field>
    </Show>
  );
}

/** Where to connect a model, between what one would do and what comes after. */
export function ConnectWriter(props: { base: string; before: string; after: string; error: unknown }) {
  return (
    <>
      <ErrorMessage error={props.error} />
      <p class="muted">
        {props.before}{' '}
        <ProjectLink base={props.base} route="providers#writing-models">
          {text('connectWriter')}
        </ProjectLink>
        {props.after}
      </p>
    </>
  );
}
