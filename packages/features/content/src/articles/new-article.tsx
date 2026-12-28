// SPDX-License-Identifier: Apache-2.0
// The article of a headline in the queue, pasted or written by a person. Their agent can hand one in as well.
import { ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { type ContentArticle, type ContentQueue, getArticleBrief, submitArticleDraft } from '@ever-pinler/runtime-api-client/api';
import { mutation, query } from '@ever-pinler/runtime-data';
import { createSignal, For, Show, untrack } from 'solid-js';
import styles from '../content.module.css';
import { keys } from '../keys.ts';
import type { ArticleFields } from '../lib/articles.ts';
import { useArticlesRefresh } from '../refresh.ts';
import { text } from '../texts/texts.ts';
import { ArticleForm } from './article-form.tsx';

/** What the article is checked against, and what its headline and the settings ask for. */
function Brief(props: { project: string; headline: string }) {
  const [open, setOpen] = createSignal(false);
  const brief = query(() => {
    const path = { id: props.project, headlineId: props.headline };
    return {
      key: keys.brief(props.project, props.headline),
      when: open(),
      // The settings may have changed since it was open the last time.
      freshFor: 0,
      read: (signal) => getArticleBrief({ path, signal }),
    };
  });
  return (
    <details class={styles.more} onToggle={(event) => setOpen(event.currentTarget.open)}>
      <summary>{text('briefTitle')}</summary>
      <div class={styles.opened}>
        <ErrorMessage error={brief.error()} />
        <Show when={brief.loading()}>
          <LoadingRows label={text('loadingBrief')} rows={3} />
        </Show>
        <Show when={brief.data()}>
          {(found) => (
            <ul class={styles.points}>
              <For each={found().instructions}>{(instruction) => <li>{instruction}</li>}</For>
            </ul>
          )}
        </Show>
      </div>
    </details>
  );
}

interface NewArticleProps {
  project: string;
  headline: ContentQueue['items'][number];
  onSaved: (article: ContentArticle) => void;
}

export function NewArticle(props: NewArticleProps) {
  const refresh = useArticlesRefresh(() => props.project);
  const submit = mutation({
    run: (fields: ArticleFields) =>
      submitArticleDraft({ path: { id: props.project, headlineId: props.headline.id }, body: { ...fields, origin: 'manual' } }),
    onDone: (article) => {
      props.onSaved(article);
      return refresh();
    },
  });
  const initial = untrack(() => ({
    title: props.headline.headline,
    slug: props.headline.slug,
    metaDescription: '',
    markdown: '',
    sources: [],
  }));
  return (
    <div class={styles.opened}>
      <p class={styles.intro}>{text('addArticleIntro')}</p>
      <Brief project={props.project} headline={props.headline.id} />
      <ArticleForm
        initial={initial}
        submitLabel={text('saveDraft')}
        note={undefined}
        waiting={submit.working()}
        error={submit.error()}
        onSave={(fields) => submit.start(fields)}
      />
    </div>
  );
}
