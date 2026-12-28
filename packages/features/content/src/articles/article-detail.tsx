// SPDX-License-Identifier: Apache-2.0
// An open article: what its checks found, its facts, its mini-tool, its approval and its text.
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { CheckList, CopyButton, ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { approveContentArticle, type ContentArticle, getContentArticle } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, Show } from 'solid-js';
import styles from '../content.module.css';
import { keys } from '../keys.ts';
import { toolWritingFinished } from '../lib/article-tools.ts';
import { originLabel } from '../lib/articles.ts';
import { whileWriting, writingUnderway } from '../lib/writing.ts';
import { useArticlesRefresh } from '../refresh.ts';
import { text } from '../texts/texts.ts';
import { ToolPanel } from '../tools/tool-panel.tsx';
import { ArticleText } from './article-text.tsx';
import { Editor } from './editor.tsx';
import { Versions } from './versions.tsx';

function Facts(props: { article: ContentArticle }) {
  return (
    <dl class="metadata">
      <div>
        <dt>{text('metaDescription')}</dt>
        <dd>{props.article.metaDescription || text('metaNotWritten')}</dd>
      </div>
      <div>
        <dt>{text('writtenBy')}</dt>
        <dd>{originLabel(props.article.origin)}</dd>
      </div>
      <div>
        <dt>{text('sources')}</dt>
        <dd>{props.article.sources.length || text('noSources')}</dd>
      </div>
    </dl>
  );
}

interface OpenProps {
  project: string;
  base: string;
  article: ContentArticle;
  /** The button a person pressed is gone, so the focus needs another place. */
  onApproved: () => void;
}

function OpenArticle(props: OpenProps) {
  const cache = useCache();
  const refresh = useArticlesRefresh(() => props.project);
  const [editing, setEditing] = createSignal(false);
  let editButton: HTMLButtonElement | undefined;
  function keep(saved: ContentArticle) {
    cache.write(keys.article(props.project, saved.id), saved);
    return refresh();
  }
  const readAgain = () => Promise.all([cache.invalidate(keys.article(props.project, props.article.id)), refresh()]);
  const approve = mutation({
    run: (contentHash: string) =>
      approveContentArticle({ path: { id: props.project, articleId: props.article.id }, body: { contentHash } }),
    onDone: (approved) => {
      props.onApproved();
      return keep(approved);
    },
    // Somebody changed the article, or a check holds it now: the page shows what stands there today.
    onFailed: readAgain,
  });
  function closeEditor() {
    editButton?.focus();
    setEditing(false);
  }
  // Only what a person sees can be approved, so not while the editor stands in the place of the text.
  const canApprove = () => props.article.state !== 'approved' && !editing();
  const isHeld = () => props.article.blocking > 0;
  return (
    <>
      <CheckList checks={props.article.checks} />
      <Facts article={props.article} />
      {/* The approval covers the mini-tool too, so a person has met it before they reach the button. */}
      <ToolPanel project={props.project} base={props.base} article={props.article} onSaved={keep} readAgain={readAgain} />
      <ErrorMessage error={approve.error()} />
      <div class={`${styles.actions} ${styles.decide}`}>
        <ForEditors>
          <Show when={canApprove()}>
            <button
              type="button"
              class="primary"
              disabled={isHeld() || approve.working()}
              onClick={() => approve.start(props.article.contentHash)}
            >
              {approve.working() ? text('approving') : text('approve', { version: props.article.revision })}
            </button>
          </Show>
          <button
            type="button"
            class="text-button"
            ref={(element) => {
              editButton = element;
            }}
            aria-expanded={editing() ? 'true' : 'false'}
            onClick={() => setEditing(!editing())}
          >
            {editing() ? text('closeEditor') : text('edit')}
          </button>
        </ForEditors>
        <CopyButton label={text('copyMarkdown')} text={props.article.markdown} />
        <CopyButton label={text('copyStructuredData')} text={JSON.stringify(props.article.jsonLd, null, 2)} />
      </div>
      <Show when={isHeld() && canApprove()}>
        <ForEditors>
          <p class="muted">{text('fixFirst')}</p>
        </ForEditors>
      </Show>
      <Show when={editing()} fallback={<ArticleText article={props.article} />}>
        <Editor project={props.project} article={props.article} onClose={closeEditor} onSaved={keep} readAgain={readAgain} />
      </Show>
      <Versions project={props.project} article={props.article} onSaved={keep} readAgain={readAgain} />
    </>
  );
}

interface DetailProps {
  project: string;
  base: string;
  articleId: string;
  onApproved: () => void;
}

export function ArticleDetail(props: DetailProps) {
  const cache = useCache();
  async function read(id: string, articleId: string, signal: AbortSignal) {
    const before = cache.peek<ContentArticle>(keys.article(id, articleId));
    const next = await getContentArticle({ path: { id, articleId }, signal });
    // A mini-tool that stopped being written left a new version, which the list shows too.
    if (toolWritingFinished(before, next)) void cache.invalidate(keys.articles(id));
    return next;
  }
  const detail = query(() => {
    const [id, articleId] = [props.project, props.articleId];
    return {
      key: keys.article(id, articleId),
      read: (signal) => read(id, articleId, signal),
      poll: (article) => (writingUnderway(article?.toolWriting) ? whileWriting : false),
    };
  });
  return (
    <div class={styles.opened}>
      <ErrorMessage error={detail.error()} />
      <Show when={detail.loading()}>
        <LoadingRows label={text('loadingArticle')} rows={3} />
      </Show>
      <Show when={detail.data()}>
        {(article) => <OpenArticle project={props.project} base={props.base} article={article()} onApproved={props.onApproved} />}
      </Show>
    </div>
  );
}
