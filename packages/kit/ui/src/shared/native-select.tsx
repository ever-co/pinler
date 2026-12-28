// SPDX-License-Identifier: Apache-2.0
import { createEffect, For } from 'solid-js';

export interface NativeChoice {
  value: string;
  label: string;
  disabled?: boolean;
}

export interface NativeSelectProps {
  id?: string;
  value: string;
  choices: readonly NativeChoice[];
  disabled?: boolean;
  required?: boolean;
  describedBy?: string;
  invalid?: 'true' | undefined;
  onPick: (value: string) => void;
}

/** The browser's own select, which phones draw best. It always shows `value`, also when the list arrives later. */
export function NativeSelect(props: NativeSelectProps) {
  let element: HTMLSelectElement | undefined;
  createEffect(
    () => [props.value, props.choices] as const,
    ([value]) => {
      if (element) element.value = value;
    },
  );
  return (
    <select
      id={props.id}
      ref={(created) => {
        element = created;
      }}
      disabled={props.disabled}
      required={props.required}
      aria-describedby={props.describedBy}
      aria-invalid={props.invalid}
      onChange={(event) => props.onPick(event.currentTarget.value)}
    >
      <For each={props.choices} keyed={(choice) => choice.value}>
        {(choice) => (
          <option value={choice().value} disabled={choice().disabled}>
            {choice().label}
          </option>
        )}
      </For>
    </select>
  );
}
