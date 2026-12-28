'use client';
import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { Project } from '../lib/models';
import {
  articleChanges, articleLine, checkKey, checksLabel, olderVersionLive, originLabel, sourceLines, type ArticleCheck, type ArticleFields,
  type ArticleSummary, type ArticleVersionSummary, type ContentArticle, type QueuedHeadline,
} from '../lib/content';
import { toolWritingFinished, toolWritingUnderway } from '../lib/article-tools';
import { ArticleCoverPanel } from './content-cover';
import { ArticleToolPanel } from './content-tool';
import { ArticleVideosPanel } from './content-videos';
import { LinkSuggestions } from './content-links';
import { CopyButton, Empty, ErrorMessage } from './shared';
import submissionStyles from './submissions.module.css';
import styles from './content.module.css';

function useArticleRefresh(projectId: string) {
  const client = useQueryClient();
  return () => Promise.all(['content-queue', 'content-articles', 'content-article', 'content-deliveries', 'content-index-pings',
    'content-repository-syncs', 'content-cms-syncs', 'content-index-checks', 'content-link-suggestions', 'content-updates']
    .map(key => client.invalidateQueries({ queryKey: [key, projectId] })));
}

function fieldsFrom(form: HTMLFormElement): ArticleFields {
  const data = new FormData(form);
  const value = (name: string) => String(data.get(name) ?? '');
  return { title: value('title').trim(), slug: value('slug').trim(), metaDescription: value('metaDescription').trim(),
    markdown: value('markdown'), sources: sourceLines(value('sources')) };
}

function ArticleForm({ initial, pending, submitLabel, onSubmit }: {
  initial: ArticleFields; pending: boolean; submitLabel: string; onSubmit: (fields: ArticleFields) => void;
}) {
  const [metaLength, setMetaLength] = useState(initial.metaDescription.length);
  return (
    <form className={submissionStyles.draft + ' ' + styles.articleForm} onSubmit={event => {
      event.preventDefault();
      onSubmit(fieldsFrom(event.currentTarget));
    }}>
      <div className="form-row">
        <label>Title<input name="title" required maxLength={160} defaultValue={initial.title} /></label>
        <label>Slug<input name="slug" required maxLength={100} pattern="[a-z0-9]+(-[a-z0-9]+)*" defaultValue={initial.slug} /></label>
      </div>
      <label className={styles.wide}>Meta description <span className="optional">{metaLength} of 70 to 160 characters</span>
        <textarea name="metaDescription" rows={2} maxLength={320} defaultValue={initial.metaDescription}
          onChange={event => setMetaLength(event.currentTarget.value.trim().length)} />
      </label>
      <label className={styles.wide}>Article in Markdown <span className="optional">The title is the page heading, so sections use ##</span>
        <textarea name="markdown" required rows={14} maxLength={200000} defaultValue={initial.markdown} />
      </label>
      <label className={styles.wide}>Sources <span className="optional">One URL per line</span>
        <textarea name="sources" rows={2} defaultValue={initial.sources.join('\n')} placeholder="https://" />
      </label>
      <div className="actions"><button className="primary" disabled={pending}>{pending ? 'Saving…' : submitLabel}</button></div>
    </form>
  );
}

// A person pastes or writes the article for a scheduled headline. Their agent can do the same over MCP.
export function NewArticle({ project, item, onDone }: { project: Project; item: QueuedHeadline; onDone: () => void }) {
  const refresh = useArticleRefresh(project.id);
  const submit = useMutation({
    mutationFn: (fields: ArticleFields) => research<ContentArticle>(
      'projects/' + project.id + '/content/headlines/' + item.id + '/article', 'POST', { ...fields, origin: 'manual' }),
    onSuccess: async () => {
      onDone();
      await refresh();
    }
  });
  const initial = { title: item.headline, slug: item.slug, metaDescription: '', markdown: '', sources: [] };
  return (
    <div className={styles.detail}>
      <p className={submissionStyles.intro}>
        Paste the article here, or ask your agent to write it: it reads the brief with get_article_brief and hands the
        draft back with submit_article_draft. Pinler checks it either way.
      </p>
      <ErrorMessage error={submit.error} />
      <ArticleForm initial={initial} pending={submit.isPending} submitLabel="Save the draft"
        onSubmit={fields => submit.mutate(fields)} />
    </div>
  );
}

export function useArticles(projectId: string) {
  return useQuery({
    queryKey: ['content-articles', projectId],
    queryFn: ({ signal }) => research<ArticleSummary[]>('projects/' + projectId + '/content/articles?limit=200', 'GET',
      undefined, undefined, signal)
  });
}

export function Articles({ project }: { project: Project }) {
  const [open, setOpen] = useState<string | null>(null);
  const articles = useArticles(project.id);
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>Articles</h2>
        {articles.data && <span className="counter">{articles.data.length}</span>}
      </div>
      <ErrorMessage error={articles.error} />
      {articles.isPending && <p role="status">Loading articles…</p>}
      {articles.data?.length === 0 && (
        <Empty title="No article yet">
          <p>Add the article for a headline in the queue, or let your agent or Pinler write it. Each one is checked before approval.</p>
        </Empty>
      )}
      {articles.data?.map(article => (
        <article className="plan-item" key={article.id}>
          <div className={submissionStyles.row}>
            <div>
              <h3>{article.title}</h3>
              <p className="muted">{articleLine(article)}</p>
              <p className={article.blocking ? styles.blocking : 'muted'}>{checksLabel(article.blocking, article.warnings)}</p>
            </div>
            <div className="actions">
              <button className="text-button" aria-expanded={open === article.id}
                onClick={() => setOpen(open === article.id ? null : article.id)}>
                {open === article.id ? 'Close' : 'Open'}
              </button>
            </div>
          </div>
          {open === article.id && <ArticleDetail project={project} articleId={article.id} />}
        </article>
      ))}
    </section>
  );
}

export function Checks({ checks }: { checks: ArticleCheck[] }) {
  if (!checks.length) return <p className="muted">All checks pass.</p>;
  return (
    <ul className={submissionStyles.reasons}>
      {checks.map((check, index) => (
        <li key={checkKey(check, index)} className={check.severity === 'blocking' ? styles.blocking : undefined}>
          {check.severity === 'blocking' ? 'To fix: ' : 'Worth a look: '}{check.message}
        </li>
      ))}
    </ul>
  );
}

export function ArticleDetail({ project, articleId }: { project: Project; articleId: string }) {
  const client = useQueryClient();
  const refresh = useArticleRefresh(project.id);
  const [editing, setEditing] = useState(false);
  const path = 'projects/' + project.id + '/content/articles/' + articleId;
  const detail = useQuery({
    queryKey: ['content-article', project.id, articleId],
    queryFn: async ({ signal }) => {
      const before = client.getQueryData<ContentArticle>(['content-article', project.id, articleId]);
      const next = await research<ContentArticle>(path, 'GET', undefined, undefined, signal);
      // A mini-tool that stopped being written left a new version, which the list shows too.
      if (toolWritingFinished(before, next)) void client.invalidateQueries({ queryKey: ['content-articles', project.id] });
      return next;
    },
    refetchInterval: query => {
      if (toolWritingUnderway(query.state.data?.toolWriting)) return 3000;
      return false;
    }
  });
  const saved = async (article: ContentArticle) => {
    client.setQueryData(['content-article', project.id, articleId], article);
    await refresh();
  };
  const save = useMutation({
    mutationFn: (changes: Partial<ArticleFields>) =>
      research<ContentArticle>(path, 'PATCH', { ...changes, revision: detail.data!.revision, origin: 'manual' }),
    onSuccess: async article => {
      setEditing(false);
      await saved(article);
    }
  });
  const approve = useMutation({
    mutationFn: (contentHash: string) => research<ContentArticle>(path + '/approve', 'POST', { contentHash }),
    onSuccess: saved,
    onError: () => refresh()
  });
  const publish = useMutation({
    mutationFn: (contentHash: string) => research<ContentArticle>(path + '/publish', 'POST', { contentHash }),
    onSuccess: saved,
    onError: () => refresh()
  });
  const unpublish = useMutation({
    mutationFn: () => research<ContentArticle>(path + '/unpublish', 'POST'),
    onSuccess: saved
  });
  const article = detail.data;
  if (detail.isPending) return <p role="status">Loading the article…</p>;
  if (!article) return <ErrorMessage error={detail.error} />;
  const approved = article.state === 'approved';
  const blocked = article.blocking > 0;
  const live = article.publishedRevision === article.revision;
  const publishable = approved && !live;
  const onSites = article.publishedRevision !== null;
  return (
    <div className={styles.detail}>
      <Checks checks={article.checks} />
      <LinkSuggestions project={project} articleId={articleId} />
      <dl className="metadata">
        <div><dt>Meta description</dt><dd>{article.metaDescription || 'Not written'}</dd></div>
        <div><dt>Written by</dt><dd>{originLabel(article.origin)}</dd></div>
        <div><dt>Sources</dt><dd>{article.sources.length || 'None listed'}</dd></div>
      </dl>
      <ErrorMessage error={save.error || approve.error || publish.error || unpublish.error} />
      <div className="actions">
        {!approved && (
          <button className="primary" disabled={blocked || approve.isPending}
            onClick={() => approve.mutate(article.contentHash)}>
            {approve.isPending ? 'Approving…' : 'Approve version ' + article.revision}
          </button>
        )}
        {publishable && (
          <button className="primary" disabled={publish.isPending} onClick={() => publish.mutate(article.contentHash)}>
            {publish.isPending ? 'Publishing…' : 'Publish version ' + article.revision}
          </button>
        )}
        {live && <span className="muted">Published version {article.revision}</span>}
        {onSites && (
          <button className="text-button" disabled={unpublish.isPending} onClick={() => unpublish.mutate()}>
            {unpublish.isPending ? 'Unpublishing…' : 'Unpublish'}
          </button>
        )}
        <button className="text-button" aria-expanded={editing} onClick={() => setEditing(!editing)}>
          {editing ? 'Close the editor' : 'Edit'}
        </button>
        <CopyButton label="Copy Markdown" text={article.markdown} />
        <CopyButton label="Copy structured data" text={JSON.stringify(article.jsonLd, null, 2)} />
      </div>
      {blocked && !approved && <p className="muted">Fix the checks marked to fix, then approve.</p>}
      {olderVersionLive(article) && (
        <p className="muted">Sites show version {article.publishedRevision} until this version is approved and published.</p>
      )}
      {editing && (
        <ArticleForm initial={article} pending={save.isPending} submitLabel="Save a new version"
          onSubmit={fields => {
            const changes = articleChanges(article, fields);
            if (!Object.keys(changes).length) {
              setEditing(false);
              return;
            }
            save.mutate(changes);
          }} />
      )}
      <ArticleCoverPanel project={project} article={article} path={path} onSaved={saved} />
      <ArticleVideosPanel project={project} article={article} path={path} onSaved={saved} />
      <ArticleToolPanel project={project} article={article} path={path} onSaved={saved}
        onWriting={() => detail.refetch()} />
      {!editing && <pre className={styles.preview}>{article.markdown}</pre>}
      <Versions project={project} articleId={articleId} revision={article.revision} />
    </div>
  );
}

function Versions({ project, articleId, revision }: { project: Project; articleId: string; revision: number }) {
  const [open, setOpen] = useState(false);
  const versions = useQuery({
    queryKey: ['content-article', project.id, articleId, 'versions', revision],
    enabled: open,
    queryFn: ({ signal }) => research<ArticleVersionSummary[]>('projects/' + project.id + '/content/articles/' + articleId +
      '/versions?limit=50', 'GET', undefined, undefined, signal)
  });
  if (revision === 1) return null;
  return (
    <details className={styles.add} onToggle={event => setOpen(event.currentTarget.open)}>
      <summary>Earlier versions</summary>
      <ErrorMessage error={versions.error} />
      {versions.isPending && open && <p role="status">Loading versions…</p>}
      <ul className={submissionStyles.reasons}>
        {versions.data?.map(version => (
          <li key={version.id}>
            Version {version.revision} by {originLabel(version.origin)}, {version.wordCount.toLocaleString('en-US')} words,{' '}
            {new Date(version.createdAt).toLocaleString()}
          </li>
        ))}
      </ul>
    </details>
  );
}
