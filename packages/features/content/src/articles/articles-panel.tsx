// SPDX-License-Identifier: Apache-2.0
// Every article of the project, latest change first, and the one a person opened.
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { Empty, ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { type ContentArticleSummary, listContentArticles } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { inEnglish } from '@ever-pinler/runtime-strings';
import { For, Show } from 'solid-js';
import styles from '../content.module.css';
import { focusWhenShown } from '../focus.ts';
import { keys } from '../keys.ts';
import { articleLine, checksLabel } from '../lib/articles.ts';
import { readWhole } from '../lib/lists.ts';
import { text } from '../texts/texts.ts';
import { ArticleDetail } from './article-detail.tsx';

interface RowProps {
  project: string;
  base: string;
  article: ContentArticleSummary;
  open: boolean;
  /** The article was just handed in from the queue, so the person goes on here. */
  landed: boolean;
  onToggle: () => void;
}

function ArticleRow(props: RowProps) {
  let title: HTMLElement | undefined;
  const focusFirst = focusWhenShown(() => props.landed);
  return (
    <li class={styles.entry}>
      <div class={styles.about}>
        <h3
          ref={(element) => {
            title = element;
            focusFirst(element);
          }}
          tabindex={-1}
        >
          {props.article.title}
        </h3>
        <p class={styles.facts}>{articleLine(props.article)}</p>
        <p class={`${styles.facts} ${props.article.blocking > 0 ? styles.held : ''}`}>
          {checksLabel(props.article.blocking, props.article.warnings)}
        </p>
      </div>
      <div class={styles.actions}>
        <button type="button" class="text-button" aria-expanded={props.open ? 'true' : 'false'} onClick={() => props.onToggle()}>
          {props.open ? text('close') : text('open')}
        </button>
      </div>
      <Show when={props.open}>
        <ArticleDetail project={props.project} base={props.base} articleId={props.article.id} onApproved={() => title?.focus()} />
      </Show>
    </li>
  );
}

interface PanelProps {
  project: string;
  base: string;
  /** The one article that is open. */
  open: string | undefined;
  /** The article that was just handed in. */
  landed: string | undefined;
  onOpen: (article: string | undefined) => void;
}

export function Articles(props: PanelProps) {
  const list = query(() => {
    const path = { id: props.project };
    return {
      key: keys.articles(props.project),
      read: (signal) => readWhole((page) => listContentArticles({ path, query: page, signal })),
    };
  });
  return (
    <section class="panel" aria-labelledby="content-articles-title">
      <div class="panel-title">
        <h2 id="content-articles-title">{text('articlesTitle')}</h2>
        <Show when={list.data()}>{(articles) => <span class="counter">{inEnglish.number(articles().length)}</span>}</Show>
      </div>
      <ErrorMessage error={list.error()} />
      <Show when={list.loading()}>
        <LoadingRows label={text('loadingArticles')} rows={3} />
      </Show>
      <Show when={list.data()?.length === 0}>
        <Empty title={text('noArticle')} icon="pen-line">
          <ForEditors first>
            <p>{text('noArticleNote')}</p>
          </ForEditors>
        </Empty>
      </Show>
      <Show when={list.data()?.length}>
        <ul class={styles.entries}>
          <For each={list.data() ?? []} keyed={(article) => article.id}>
            {(article) => (
              <ArticleRow
                project={props.project}
                base={props.base}
                article={article()}
                open={props.open === article().id}
                landed={props.landed === article().id}
                onToggle={() => props.onOpen(props.open === article().id ? undefined : article().id)}
              />
            )}
          </For>
        </ul>
      </Show>
    </section>
  );
}
