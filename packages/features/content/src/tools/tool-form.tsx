// SPDX-License-Identifier: Apache-2.0
// The form of a mini-tool a person sets by hand.
import { ErrorMessage, Field, focusFirstProblem } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { type ArticleToolInput, type ContentArticle, setContentArticleTool } from '@ever-pinler/runtime-api-client/api';
import { mutation } from '@ever-pinler/runtime-data';
import { createSignal, Show, untrack } from 'solid-js';
import styles from '../content.module.css';
import { focusWhenShown } from '../focus.ts';
import { toolHeight, toolHeights, toolLimits } from '../lib/article-tools.ts';
import { changedMeanwhile } from '../lib/articles.ts';
import { text } from '../texts/texts.ts';

interface FormProps {
  project: string;
  article: ContentArticle;
  onSaved: (article: ContentArticle) => unknown;
  onCancel: () => void;
  /** Reads the article again. It settles once the article is there. */
  readAgain: () => Promise<unknown>;
}

export function ToolForm(props: FormProps) {
  const opened = untrack(() => props.article);
  // The version the tool goes into: the one the form opened with, and after a refusal the one saved meanwhile.
  const [base, setBase] = createSignal(opened.revision);
  const [problem, setProblem] = createSignal<string>();
  const focusFirst = focusWhenShown();
  const save = mutation({
    run: (tool: Omit<ArticleToolInput, 'revision'>) =>
      setContentArticleTool({ path: { id: props.project, articleId: opened.id }, body: { ...tool, revision: base() } }),
    onDone: props.onSaved,
    onFailed: async (error) => {
      if (!(error instanceof ApiError) || error.code !== changedMeanwhile) return;
      await props.readAgain();
      setBase(props.article.revision);
    },
  });
  function submit(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
    event.preventDefault();
    const form = event.currentTarget;
    const typed = new FormData(form);
    const value = (name: string) => String(typed.get(name) ?? '');
    const height = toolHeight(value('height'));
    setProblem(height === undefined ? text('toolHeightProblem', toolHeights) : undefined);
    if (height === undefined) {
      requestAnimationFrame(() => focusFirstProblem(form));
      return;
    }
    save.start({ title: value('title').trim(), html: value('html'), height });
  }
  return (
    <form class={`${styles.draft} ${styles.sheet}`} aria-label={text('toolTitle')} onSubmit={submit}>
      <div class="form-row">
        <Field label={text('toolName')} note={text('toolNameNote')}>
          {(control) => (
            <input
              id={control.id}
              ref={focusFirst}
              name="title"
              required
              maxlength={toolLimits.title}
              placeholder={text('toolNameExample')}
              readonly={save.working()}
              defaultValue={opened.tool?.title ?? ''}
              aria-describedby={control.describedBy}
            />
          )}
        </Field>
        <Field label={text('toolHeight')} note={text('toolHeightNote', toolHeights)} problem={problem()}>
          {(control) => (
            <input
              id={control.id}
              name="height"
              inputmode="numeric"
              readonly={save.working()}
              defaultValue={String(opened.tool?.height ?? toolHeights.usual)}
              aria-describedby={control.describedBy}
              aria-invalid={control.invalid}
            />
          )}
        </Field>
      </div>
      <Field label={text('toolHtml')} help={text('toolHtmlNote')}>
        {(control) => (
          <textarea
            id={control.id}
            name="html"
            class={styles.code}
            required
            rows={12}
            maxlength={toolLimits.html}
            spellcheck={false}
            readonly={save.working()}
            defaultValue={opened.tool?.html ?? ''}
            aria-describedby={control.describedBy}
          />
        )}
      </Field>
      <ErrorMessage error={save.error()} />
      <Show when={base() !== opened.revision}>
        <p class="muted">{text('toolSavedMeanwhile', { version: base() })}</p>
      </Show>
      <div class={styles.actions}>
        <button type="submit" class="primary" disabled={save.working()}>
          {save.working() ? text('saving') : text('saveTool')}
        </button>
        <button type="button" class="text-button" onClick={() => props.onCancel()}>
          {text('cancel')}
        </button>
      </div>
    </form>
  );
}
