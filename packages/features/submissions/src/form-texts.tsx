// SPDX-License-Identifier: Apache-2.0
// The words of a web form: each field the destination publishes a length for, and a description of this entry's own.
import { CopyButton } from '@ever-pinler/kit-ui';
import { createSignal, For, Show, untrack } from 'solid-js';
import { type FormText, formFieldLabel, formTextCount, formTextTooLong } from './labels.ts';
import styles from './submissions.module.css';
import { text } from './texts/texts.ts';

/** The fields whose length the destination's form publishes, each with the words to paste or a note to write it there. */
export function FormTexts(props: { fields: FormText[] }) {
  return (
    <div>
      <h4>{text('formAsks')}</h4>
      <p class={styles.muted}>{text('formAsksNote')}</p>
      <ul class={styles.formTexts}>
        <For each={props.fields}>
          {(field) => (
            <li class={styles.formText}>
              <div class={styles.formTextHead}>
                <span class={styles.formTextName}>{formFieldLabel(field.name)}</span>
                <span class={formTextTooLong(field) ? styles.over : styles.muted}>{formTextCount(field)}</span>
                <Show when={field.text}>{(words) => <CopyButton label={text('copy')} text={words()} />}</Show>
              </div>
              <Show when={field.text} fallback={<p class={styles.muted}>{text('writeOnForm')}</p>}>
                {(words) => <p class={styles.body}>{words()}</p>}
              </Show>
            </li>
          )}
        </For>
      </ul>
    </div>
  );
}

/** A description written for this destination's form over the profile's, or given back to it. */
export function FormDescription(props: {
  written: string | null | undefined;
  placeholder: string;
  working: boolean;
  onSave: (description: string | null) => void;
}) {
  // What the person typed stays while the entry is read again after another change; only giving it back clears it.
  const [draft, setDraft] = createSignal(untrack(() => props.written ?? ''));
  return (
    <details class={styles.rewrite}>
      <summary>{text('writeFormDescription')}</summary>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          const description = draft().trim();
          props.onSave(description || null);
        }}
      >
        <textarea
          name="description"
          class={styles.prose}
          rows={5}
          maxlength={4000}
          value={draft()}
          onInput={(event) => setDraft(event.currentTarget.value)}
          placeholder={props.placeholder}
          aria-label={text('writeFormDescription')}
        />
        <div class={`actions ${styles.actions}`}>
          <button type="submit" disabled={props.working}>
            {text('useDescription')}
          </button>
          <Show when={props.written}>
            <button
              type="button"
              class="text-button"
              disabled={props.working}
              onClick={() => {
                setDraft('');
                props.onSave(null);
              }}
            >
              {text('toProfileDescription')}
            </button>
          </Show>
        </div>
      </form>
    </details>
  );
}
