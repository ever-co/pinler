// SPDX-License-Identifier: Apache-2.0
// The form of an article, for a new one and for a new version of one.
import { ErrorMessage, Field, focusFirstProblem } from '@ever-pinler/kit-ui';
import { createSignal, Show, untrack } from 'solid-js';
import styles from '../content.module.css';
import { focusWhenShown } from '../focus.ts';
import { type ArticleFields, sourcesProblem } from '../lib/articles.ts';
import { linesOf } from '../lib/headlines.ts';
import { text } from '../texts/texts.ts';

function fieldsOf(form: HTMLFormElement): ArticleFields {
  const typed = new FormData(form);
  const value = (name: string) => String(typed.get(name) ?? '');
  return {
    title: value('title').trim(),
    slug: value('slug').trim(),
    metaDescription: value('metaDescription').trim(),
    markdown: value('markdown'),
    sources: linesOf(value('sources')),
  };
}

interface FormProps {
  initial: ArticleFields;
  submitLabel: string;
  /** What a person should know before saving. */
  note: string | undefined;
  waiting: boolean;
  error: unknown;
  onSave: (fields: ArticleFields) => void;
}

export function ArticleForm(props: FormProps) {
  // What the form opened with. An article read again later changes nothing a person typed.
  const opened = untrack(() => props.initial);
  const [metaLength, setMetaLength] = createSignal(opened.metaDescription.length);
  const [problem, setProblem] = createSignal<string>();
  const focusFirst = focusWhenShown();
  function submit(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
    event.preventDefault();
    const form = event.currentTarget;
    const fields = fieldsOf(form);
    const found = sourcesProblem(fields.sources);
    setProblem(found);
    if (found) {
      requestAnimationFrame(() => focusFirstProblem(form));
      return;
    }
    props.onSave(fields);
  }
  return (
    <form class={`${styles.draft} ${styles.sheet}`} onSubmit={submit}>
      <div class="form-row">
        <Field label={text('titleField')}>
          {(control) => (
            <input
              id={control.id}
              ref={focusFirst}
              name="title"
              required
              maxlength={160}
              readonly={props.waiting}
              defaultValue={opened.title}
            />
          )}
        </Field>
        <Field label={text('slugField')}>
          {(control) => (
            <input
              id={control.id}
              name="slug"
              required
              maxlength={100}
              pattern="[a-z0-9]+(-[a-z0-9]+)*"
              readonly={props.waiting}
              defaultValue={opened.slug}
            />
          )}
        </Field>
      </div>
      <Field label={text('metaDescription')} note={text('metaLength', { length: metaLength() })}>
        {(control) => (
          <textarea
            id={control.id}
            name="metaDescription"
            class={styles.prose}
            rows={2}
            maxlength={320}
            readonly={props.waiting}
            defaultValue={opened.metaDescription}
            aria-describedby={control.describedBy}
            onInput={(event) => setMetaLength(event.currentTarget.value.trim().length)}
          />
        )}
      </Field>
      <Field label={text('markdownField')} note={text('markdownNote')}>
        {(control) => (
          <textarea
            id={control.id}
            name="markdown"
            class={styles.prose}
            required
            rows={14}
            maxlength={200000}
            readonly={props.waiting}
            defaultValue={opened.markdown}
            aria-describedby={control.describedBy}
          />
        )}
      </Field>
      <Field label={text('sources')} note={text('sourcesNote')} problem={problem()}>
        {(control) => (
          <textarea
            id={control.id}
            name="sources"
            class={styles.prose}
            rows={2}
            placeholder={text('sourcesExample')}
            readonly={props.waiting}
            defaultValue={opened.sources.join('\n')}
            aria-describedby={control.describedBy}
            aria-invalid={control.invalid}
          />
        )}
      </Field>
      <ErrorMessage error={props.error} />
      <Show when={props.note}>{(note) => <p class="muted">{note()}</p>}</Show>
      <div class={styles.actions}>
        <button type="submit" class="primary" disabled={props.waiting}>
          {props.waiting ? text('saving') : props.submitLabel}
        </button>
      </div>
    </form>
  );
}
