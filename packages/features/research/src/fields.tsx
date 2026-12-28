// SPDX-License-Identifier: Apache-2.0
/** The fields an operation asks for, as its supplier describes them. */
import { Field, NativeSelect } from '@ever-pinler/kit-ui';
import type { ConnectionsInputField } from '@ever-pinler/runtime-api-client/api';
import { For, Show } from 'solid-js';
import type { ResearchForm } from './form.ts';
import { rawName } from './labels.ts';
import { platformName } from './names.ts';
import { text } from './texts/texts.ts';

const isOfIndex = (capability: string) => capability === 'market-sources' || capability === 'market-history';

/** The choices of a field. The engine of an answer index goes by the name people know, and has a known default. */
function choicesOf(field: ConnectionsInputField, capability: string) {
  const isPlatform = field.name === 'platform' && isOfIndex(capability);
  const preset = isPlatform ? text('defaultPlatform') : text('defaultOption');
  const options = (field.options ?? []).map((option) => ({ value: option, label: isPlatform ? platformName(option) : option }));
  return [{ value: '', label: field.required ? text('chooseOption') : preset }, ...options];
}

function inputType(field: ConnectionsInputField, capability: string) {
  if (field.type === 'number') return 'number';
  const isDate = capability === 'market-history' && (field.name === 'dateFrom' || field.name === 'dateTo');
  return isDate ? 'date' : 'text';
}

function InputField(props: { field: ConnectionsInputField; capability: string; value: string; onValue: (value: string) => void }) {
  const note = () => (props.field.required ? undefined : text('optional'));
  return (
    <Show
      when={props.field.type !== 'switch'}
      fallback={
        <label class="check">
          <input type="checkbox" checked={props.value === 'on'} onChange={(event) => props.onValue(event.currentTarget.checked ? 'on' : '')} />
          {props.field.label}
        </label>
      }
    >
      <Field label={props.field.label} note={note()}>
        {(control) => (
          <Show
            when={props.field.type !== 'select'}
            fallback={
              <NativeSelect
                id={control.id}
                value={props.value}
                choices={choicesOf(props.field, props.capability)}
                required={props.field.required}
                describedBy={control.describedBy}
                onPick={props.onValue}
              />
            }
          >
            <Show
              when={props.field.type !== 'textarea'}
              fallback={
                <textarea
                  id={control.id}
                  rows={6}
                  required={props.field.required}
                  placeholder={props.field.placeholder}
                  aria-describedby={control.describedBy}
                  value={props.value}
                  onInput={(event) => props.onValue(event.currentTarget.value)}
                />
              }
            >
              <input
                id={control.id}
                type={inputType(props.field, props.capability)}
                inputmode={props.field.type === 'number' ? 'decimal' : undefined}
                step={props.field.step ?? undefined}
                min={props.field.min}
                max={props.field.max}
                required={props.field.required}
                placeholder={props.field.placeholder}
                aria-describedby={control.describedBy}
                value={props.value}
                onInput={(event) => props.onValue(event.currentTarget.value)}
              />
            </Show>
          </Show>
        )}
      </Field>
    </Show>
  );
}

/** The described fields of the chosen operation, or one text field for an operation without a description. */
export function OperationFields(props: { form: ResearchForm; onType: (name: string, value: string) => void }) {
  return (
    <Show
      when={props.form.fields()}
      fallback={
        <Field label={text('rawInput')} problem={props.form.input().kind === 'broken' ? text('notAnObject') : undefined}>
          {(control) => (
            <textarea
              id={control.id}
              rows={6}
              required
              aria-describedby={control.describedBy}
              aria-invalid={control.invalid}
              value={props.form.values()[rawName] ?? '{}'}
              onInput={(event) => props.onType(rawName, event.currentTarget.value)}
            />
          )}
        </Field>
      }
    >
      {(described) => (
        <For each={described()}>
          {(field) => <InputField field={field} capability={props.form.capability()} value={props.form.values()[field.name] ?? ''} onValue={(value) => props.onType(field.name, value)} />}
        </For>
      )}
    </Show>
  );
}
