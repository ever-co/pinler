// SPDX-License-Identifier: Apache-2.0
import type { JSX } from '@solidjs/web';
import { createUniqueId, Show } from 'solid-js';
import styles from './form.module.css';

/** What the control inside a field takes over, so a screen reader ties everything together. */
export interface FieldControl {
  readonly id: string;
  readonly describedBy: string | undefined;
  readonly invalid: 'true' | undefined;
}

export interface FieldProps {
  label: string;
  /** A word beside the label, such as "Optional". */
  note?: string;
  help?: string;
  /** What is wrong with the value, in the words of the server. */
  problem?: string;
  children: (control: FieldControl) => JSX.Element;
}

/** A label, the control it names, and what a person should know about it. */
export function Field(props: FieldProps) {
  const id = createUniqueId();
  const noteId = `${id}-note`;
  const helpId = `${id}-help`;
  const problemId = `${id}-problem`;
  const control: FieldControl = {
    id,
    get describedBy() {
      const parts = [props.problem && problemId, props.note && noteId, props.help && helpId];
      return parts.filter(Boolean).join(' ') || undefined;
    },
    get invalid() {
      return props.problem ? 'true' : undefined;
    },
  };
  return (
    <div class={styles.field}>
      <div class={styles.name}>
        <label for={id}>{props.label}</label>
        <Show when={props.note}>
          <span id={noteId} class="optional">
            {props.note}
          </span>
        </Show>
      </div>
      {props.children(control)}
      <Show when={props.problem}>
        <p id={problemId} class={styles.problem}>
          {props.problem}
        </p>
      </Show>
      <Show when={props.help}>
        <p id={helpId} class={styles.help}>
          {props.help}
        </p>
      </Show>
    </div>
  );
}

/** Takes the person to the first field that was refused. */
export function focusFirstProblem(form: HTMLFormElement) {
  form.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus();
}
