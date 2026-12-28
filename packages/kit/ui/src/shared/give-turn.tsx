// SPDX-License-Identifier: Apache-2.0
import { createSignal } from 'solid-js';
import { Field } from '../form/field.tsx';
import { Dialog } from '../primitives/dialog.tsx';
import { text } from '../texts/texts.ts';
import { NativeSelect } from './native-select.tsx';
import type { TurnPerson } from './turn-row.tsx';
import styles from './turn-row.module.css';

export interface GiveTurnProps {
  open: boolean;
  sentence: string;
  people: readonly TurnPerson[];
  onGive: (person: string) => void;
  onClose: () => void;
}

/** Asks who decides in place of the reader. */
export function GiveTurn(props: GiveTurnProps) {
  const [chosen, setChosen] = createSignal<string>();
  // The people can change while the dialog is closed, and somebody chosen before may be gone.
  const person = () => {
    const kept = props.people.find(({ id }) => id === chosen());
    return (kept ?? props.people[0])?.id ?? '';
  };
  const choices = () => props.people.map(({ id, name }) => ({ value: id, label: name }));
  function give(event: SubmitEvent) {
    event.preventDefault();
    props.onGive(person());
  }
  return (
    <Dialog
      title={text('giveTitle')}
      description={props.sentence}
      closeLabel={text('close')}
      open={props.open}
      onOpenChange={(open) => {
        if (!open) props.onClose();
      }}
    >
      <form class={styles.give} onSubmit={give}>
        <Field label={text('person')} help={text('giveHelp')}>
          {(control) => (
            <NativeSelect id={control.id} describedBy={control.describedBy} value={person()} choices={choices()} onPick={setChosen} />
          )}
        </Field>
        <button type="submit" class="primary">
          {text('give')}
        </button>
      </form>
    </Dialog>
  );
}
