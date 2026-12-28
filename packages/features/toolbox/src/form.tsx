// SPDX-License-Identifier: Apache-2.0
import { Field } from '@ever-pinler/kit-ui';
import type { FieldProblem } from '@ever-pinler/runtime-api-client';
import { listWords } from '@ever-pinler/runtime-strings';
import { For, Match, Show, Switch } from 'solid-js';
import { type InputField, labelOfName, type LocalProblem, problemOf, type Together } from './input.ts';
import { text } from './texts/texts.ts';
import styles from './toolbox.module.css';

/** The problems of a form in the words of this page, beside those the server named. */
export function problemsOf(local: readonly LocalProblem[], server: readonly FieldProblem[]): FieldProblem[] {
  const named = local.map(({ path, kind }) => ({ path, message: text(`problem.${kind}`) }));
  return [...named, ...server];
}

function Control(props: { field: InputField; id: string; describedBy?: string; invalid?: 'true'; disabled: boolean }) {
  const choices = () => {
    const all = props.field.choices.map((value) => ({ value: JSON.stringify(value), label: String(value) }));
    return props.field.required ? all : [{ value: '', label: text('noChoice') }, ...all];
  };
  return (
    <Switch
      fallback={
        <input
          id={props.id}
          name={props.field.name}
          type={props.field.inputType}
          defaultValue={String(props.field.initial)}
          placeholder={props.field.placeholder}
          required={props.field.required}
          disabled={props.disabled}
          aria-describedby={props.describedBy}
          aria-invalid={props.invalid}
          autocomplete="off"
        />
      }
    >
      <Match when={props.field.kind === 'number' || props.field.kind === 'integer'}>
        <input
          id={props.id}
          name={props.field.name}
          type="number"
          inputmode="decimal"
          step={props.field.kind === 'integer' ? '1' : 'any'}
          min={props.field.min}
          max={props.field.max}
          defaultValue={String(props.field.initial)}
          placeholder={props.field.placeholder}
          required={props.field.required}
          disabled={props.disabled}
          aria-describedby={props.describedBy}
          aria-invalid={props.invalid}
        />
      </Match>
      <Match when={props.field.kind === 'choice'}>
        <select id={props.id} name={props.field.name} disabled={props.disabled} aria-describedby={props.describedBy} aria-invalid={props.invalid}>
          <For each={choices()}>
            {(choice) => (
              <option value={choice.value} defaultSelected={choice.value === props.field.initial}>
                {choice.label}
              </option>
            )}
          </For>
        </select>
      </Match>
      <Match when={props.field.kind === 'lines' || props.field.kind === 'json'}>
        <textarea
          id={props.id}
          name={props.field.name}
          rows={4}
          defaultValue={String(props.field.initial)}
          required={props.field.required}
          disabled={props.disabled}
          aria-describedby={props.describedBy}
          aria-invalid={props.invalid}
        />
      </Match>
    </Switch>
  );
}

function helpOf(field: InputField) {
  const parts = [field.help];
  if (field.kind === 'lines') parts.push(text('oneEachLine'));
  if (field.kind === 'json') parts.push(text('writeJson'));
  return parts.filter(Boolean).join(' ') || undefined;
}

/** The fields of what a tool, a job or a recipe takes, with the problems of the last try beside each. */
export function InputFields(props: { fields: readonly InputField[]; together: Together; problems: readonly FieldProblem[]; disabled: boolean }) {
  const together = () => props.together.map((names) => listWords(names.map(labelOfName)));
  return (
    <>
      <Show when={props.fields.length === 0}>
        <p class={styles.muted}>{text('takesNothing')}</p>
      </Show>
      <Show when={together().length > 0}>
        <p class={styles.muted}>{text('giveOneOf', { choices: together().join(` ${text('or')} `) })}</p>
      </Show>
      <div class={styles.fields}>
        <For each={props.fields}>
          {(field) => (
            <Show
              when={field.kind === 'boolean'}
              fallback={
                <Field label={field.label} note={field.required ? undefined : text('optional')} help={helpOf(field)} problem={problemOf(props.problems, field.name)}>
                  {(control) => <Control field={field} id={control.id} describedBy={control.describedBy} invalid={control.invalid} disabled={props.disabled} />}
                </Field>
              }
            >
              <label class="check">
                <input type="checkbox" name={field.name} defaultChecked={field.initial === true} disabled={props.disabled} />
                <span>{field.label}</span>
              </label>
            </Show>
          )}
        </For>
      </div>
    </>
  );
}
