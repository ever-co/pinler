// SPDX-License-Identifier: Apache-2.0
import * as Parts from '@kobalte/core/select';
import { createMemo } from 'solid-js';
import { Icon } from '../icon.tsx';
import styles from './primitives.module.css';

export interface Choice {
  value: string;
  label: string;
  disabled?: boolean;
}

export interface ChoiceListProps {
  label: string;
  placeholder: string;
  choices: Choice[];
  value: string | null;
  onChange: (value: string) => void;
}

/** One choice from a list that needs more than a native `select` can draw. Carried screens keep the native one. */
export function ChoiceList(props: ChoiceListProps) {
  const chosen = createMemo(() => props.choices.find((choice) => choice.value === props.value) ?? null);
  return (
    <Parts.Root<Choice>
      class={styles.field}
      options={props.choices}
      optionValue="value"
      optionTextValue="label"
      optionDisabled="disabled"
      value={chosen()}
      onChange={(choice: Choice | null) => choice && props.onChange(choice.value)}
      disallowEmptySelection
      placeholder={props.placeholder}
      itemComponent={(entry) => (
        <Parts.Item item={entry.item} class={styles.entry}>
          <Parts.ItemLabel>{entry.item.rawValue.label}</Parts.ItemLabel>
        </Parts.Item>
      )}
    >
      <Parts.Label class={styles.label}>{props.label}</Parts.Label>
      <Parts.Trigger>
        <Parts.Value<Choice>>{(state) => state.selectedOption()?.label}</Parts.Value>
        <Parts.Icon>
          <Icon name="chevron-right" class={styles.chevron} />
        </Parts.Icon>
      </Parts.Trigger>
      <Parts.Portal>
        <Parts.Content class={[styles.layer, styles.list]}>
          <Parts.Listbox class={styles.options} />
        </Parts.Content>
      </Parts.Portal>
    </Parts.Root>
  );
}
