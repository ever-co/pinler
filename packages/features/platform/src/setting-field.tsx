// SPDX-License-Identifier: Apache-2.0
import { Field, type FieldControl, NativeSelect, Switch } from '@ever-pinler/kit-ui';
import type { FormField } from '@ever-pinler/runtime-api-client/platform';
import type { JSX } from '@solidjs/web';
import { untrack } from 'solid-js';
import { text } from './texts/texts.ts';

interface SettingFieldProps {
  field: FormField;
  value: string | boolean;
  problem?: string;
  onChange: (value: string | boolean) => void;
}

type ControlProps = SettingFieldProps & { control: FieldControl };

function TextControl(props: ControlProps) {
  return (
    <input
      id={props.control.id}
      value={String(props.value)}
      required={props.field.required}
      maxlength={props.field.maxLength}
      placeholder={props.field.placeholder}
      autocomplete="off"
      aria-describedby={props.control.describedBy}
      aria-invalid={props.control.invalid}
      onInput={(event) => props.onChange(event.currentTarget.value)}
    />
  );
}

function LongTextControl(props: ControlProps) {
  return (
    <textarea
      id={props.control.id}
      rows={4}
      value={String(props.value)}
      required={props.field.required}
      maxlength={props.field.maxLength}
      placeholder={props.field.placeholder}
      aria-describedby={props.control.describedBy}
      aria-invalid={props.control.invalid}
      onInput={(event) => props.onChange(event.currentTarget.value)}
    />
  );
}

function NumberControl(props: ControlProps) {
  return (
    <input
      id={props.control.id}
      type="number"
      value={String(props.value)}
      required={props.field.required}
      min={props.field.minimum}
      max={props.field.maximum}
      step={props.field.whole ? 1 : 'any'}
      placeholder={props.field.placeholder}
      aria-describedby={props.control.describedBy}
      aria-invalid={props.control.invalid}
      onInput={(event) => props.onChange(event.currentTarget.value)}
    />
  );
}

function SwitchControl(props: ControlProps) {
  return (
    <Switch
      id={props.control.id}
      describedBy={props.control.describedBy}
      on={props.value === true}
      onSwitch={props.onChange}
    />
  );
}

function SelectControl(props: ControlProps) {
  const choices = () => {
    const offered = props.field.choices ?? [];
    const value = String(props.value);
    const isOffered = offered.some((choice) => choice.value === value);
    // A list can change after the choice was saved, and what is saved must not look like something else.
    if (value && !isOffered) return [{ value, label: value }, ...offered];
    if (props.field.required && value) return offered;
    const nothing = props.field.required ? text('choose') : text('noChoice');
    return [{ value: '', label: nothing }, ...offered];
  };
  return (
    <NativeSelect
      id={props.control.id}
      value={String(props.value)}
      choices={choices()}
      required={props.field.required}
      describedBy={props.control.describedBy}
      invalid={props.control.invalid}
      onPick={props.onChange}
    />
  );
}

const controls: Record<FormField['type'], (props: ControlProps) => JSX.Element> = {
  text: TextControl,
  textarea: LongTextControl,
  number: NumberControl,
  switch: SwitchControl,
  select: SelectControl,
};

/** One field of a form that a manifest describes. */
export function SettingField(props: SettingFieldProps) {
  const Control = controls[untrack(() => props.field.type)];
  const note = () => {
    const isAskedFor = props.field.required || props.field.type === 'switch';
    return isAskedFor ? undefined : text('optional');
  };
  return (
    <Field label={props.field.label} note={note()} help={props.field.help} problem={props.problem}>
      {(control) => <Control {...props} control={control} />}
    </Field>
  );
}
