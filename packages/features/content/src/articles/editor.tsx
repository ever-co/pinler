// SPDX-License-Identifier: Apache-2.0
// Editing an article: a save makes a new version of the one a person read.
import { ApiError } from '@ever-pinler/runtime-api-client';
import { type ArticleUpdateInput, type ContentArticle, updateContentArticle } from '@ever-pinler/runtime-api-client/api';
import { mutation } from '@ever-pinler/runtime-data';
import { createSignal, Show, untrack } from 'solid-js';
import { type ArticleFields, articleChanges, changedMeanwhile } from '../lib/articles.ts';
import { text } from '../texts/texts.ts';
import { ArticleForm } from './article-form.tsx';
import { ArticleText } from './article-text.tsx';

interface EditorProps {
  project: string;
  article: ContentArticle;
  onClose: () => void;
  onSaved: (article: ContentArticle) => unknown;
  /** Reads the article again. It settles once the article is there. */
  readAgain: () => Promise<unknown>;
}

export function Editor(props: EditorProps) {
  const opened = untrack(() => props.article);
  // The version a save takes the place of: the one the form opened with, and after a refusal the one shown below it.
  const [base, setBase] = createSignal(opened);
  const isLate = () => base().revision !== opened.revision;
  const save = mutation({
    run: (changes: ArticleUpdateInput) =>
      updateContentArticle({ path: { id: props.project, articleId: opened.id }, body: { ...changes, origin: 'manual' } }),
    onDone: (saved) => {
      props.onClose();
      return props.onSaved(saved);
    },
    onFailed: async (error) => {
      if (!(error instanceof ApiError) || error.code !== changedMeanwhile) return;
      await props.readAgain();
      setBase(props.article);
    },
  });
  function submit(fields: ArticleFields) {
    const changes = articleChanges(base(), fields);
    // An unchanged form makes no new version, so an approval stays.
    if (Object.keys(changes).length === 0) return props.onClose();
    save.start({ ...changes, revision: base().revision });
  }
  // The version can also be approved by somebody else while the form is open.
  const isApproved = () => (props.article.revision === base().revision ? props.article : base()).state === 'approved';
  function note() {
    const sentences: string[] = [];
    if (isLate()) sentences.push(text('savedMeanwhile', { version: base().revision }));
    if (isApproved()) sentences.push(text('approvalEnds'));
    return sentences.join(' ') || undefined;
  }
  return (
    <>
      <ArticleForm
        initial={opened}
        submitLabel={text('saveVersion')}
        note={note()}
        waiting={save.working()}
        error={save.error()}
        onSave={submit}
      />
      <Show when={isLate()}>
        <ArticleText article={base()} />
      </Show>
    </>
  );
}
