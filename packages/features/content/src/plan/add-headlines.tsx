// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, Field } from '@ever-pinler/kit-ui';
import { addContentHeadlines } from '@ever-pinler/runtime-api-client/api';
import { mutation } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import styles from '../content.module.css';
import { addInParts, linesOf, skippedLine } from '../lib/headlines.ts';
import { usePlanRefresh } from '../refresh.ts';
import { text } from '../texts/texts.ts';

/** Headlines a person already has, straight into the queue. Those that could not be sent stay in the field. */
export function AddHeadlines(props: { project: string }) {
  const refresh = usePlanRefresh(() => props.project);
  const [typed, setTyped] = createSignal('');
  const add = mutation({
    run: (headlines: string[]) =>
      addInParts(headlines, (part) =>
        addContentHeadlines({ path: { id: props.project }, body: { headlines: part.map((headline) => ({ headline })) } }),
      ),
    onDone: (added) => {
      setTyped(added.left.join('\n'));
      return refresh();
    },
  });
  const skipped = () => add.answer()?.skipped ?? [];
  function submit(event: SubmitEvent) {
    event.preventDefault();
    const headlines = linesOf(typed());
    if (headlines.length > 0) add.start(headlines);
  }
  return (
    <details class={styles.more}>
      <summary>{text('addTitle')}</summary>
      <form class={styles.form} onSubmit={submit}>
        <Field label={text('addField')}>
          {(control) => (
            <textarea
              id={control.id}
              class={styles.prose}
              rows={4}
              placeholder={text('addExample')}
              value={typed()}
              readonly={add.working()}
              onInput={(event) => setTyped(event.currentTarget.value)}
            />
          )}
        </Field>
        <ErrorMessage error={add.answer()?.error ?? add.error()} />
        <Show when={skipped().length > 0}>
          <ul class={styles.skipped}>
            <For each={skipped()}>{(item) => <li>{skippedLine(item)}</li>}</For>
          </ul>
        </Show>
        <div class={styles.actions}>
          <button type="submit" disabled={add.working()}>
            {add.working() ? text('adding') : text('add')}
          </button>
        </div>
      </form>
    </details>
  );
}
