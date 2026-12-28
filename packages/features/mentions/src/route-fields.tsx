// SPDX-License-Identifier: Apache-2.0
// The fields an answer route has of its own, such as its engine or its model.
import { Field, type FieldControl, NativeSelect } from '@ever-pinler/kit-ui';
import type { ConnectionsInputField } from '@ever-pinler/runtime-api-client/api';
import { For, Match, Show, Switch } from 'solid-js';
import { text } from './texts/texts.ts';
import type { RouteValues } from './tracking.ts';

interface InputProps {
  field: ConnectionsInputField;
  value: string;
  onValue: (value: string) => void;
}

function choicesOf(field: ConnectionsInputField) {
  const none = { value: '', label: field.required ? text('chooseOption') : text('defaultOption') };
  return [none, ...(field.options ?? []).map((option) => ({ value: option, label: option }))];
}

function RouteInput(props: InputProps & { control: FieldControl }) {
  return (
    <Switch
      fallback={
        <input
          id={props.control.id}
          type={props.field.type === 'number' ? 'number' : 'text'}
          step={props.field.step}
          min={props.field.min}
          max={props.field.max}
          required={props.field.required}
          placeholder={props.field.placeholder}
          aria-describedby={props.control.describedBy}
          value={props.value}
          onInput={(event) => props.onValue(event.currentTarget.value)}
        />
      }
    >
      <Match when={props.field.type === 'select'}>
        <NativeSelect
          id={props.control.id}
          value={props.value}
          choices={choicesOf(props.field)}
          required={props.field.required}
          describedBy={props.control.describedBy}
          onPick={props.onValue}
        />
      </Match>
      <Match when={props.field.type === 'textarea'}>
        <textarea
          id={props.control.id}
          rows={6}
          required={props.field.required}
          placeholder={props.field.placeholder}
          aria-describedby={props.control.describedBy}
          value={props.value}
          onInput={(event) => props.onValue(event.currentTarget.value)}
        />
      </Match>
    </Switch>
  );
}

function RouteField(props: InputProps) {
  return (
    <Field label={props.field.label} note={props.field.required ? undefined : text('optional')}>
      {(control) => <RouteInput {...props} control={control} />}
    </Field>
  );
}

interface RouteFieldsProps {
  description: string;
  fields: readonly ConnectionsInputField[];
  values: RouteValues;
  onValue: (name: string, value: string) => void;
}

export function RouteFields(props: RouteFieldsProps) {
  return (
    <>
      <Show when={props.description}>
        <p class="muted">{props.description}</p>
      </Show>
      <Show when={props.fields.length > 0}>
        <div class="form-row">
          <For each={props.fields}>
            {(field) => <RouteField field={field} value={props.values[field.name] ?? ''} onValue={(value) => props.onValue(field.name, value)} />}
          </For>
        </div>
      </Show>
    </>
  );
}
