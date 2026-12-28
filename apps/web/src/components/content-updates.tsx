'use client';
import { useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { Project } from '../lib/models';
import { articlesToUpdate, losingLine, markdownLink, newerPagesLine, pageName, publishedLine, sharedLine,
  type ArticleToUpdate, type ContentUpdates } from '../lib/links';
import { ArticleDetail } from './content-articles';
import { CopyButton, Empty, ErrorMessage } from './shared';
import submissionStyles from './submissions.module.css';
import styles from './content.module.css';

function listedArticles(updates: ContentUpdates | undefined) {
  if (!updates) return [];
  return articlesToUpdate(updates);
}

function openLabel(open: boolean) {
  if (open) return 'Close';
  return 'Open';
}

// Published articles worth a new version: pages they could link to now, and clicks they are losing.
export function ArticlesToUpdate({ project }: { project: Project }) {
  const [open, setOpen] = useState<string | null>(null);
  const updates = useQuery({
    queryKey: ['content-updates', project.id],
    queryFn: ({ signal }) => research<ContentUpdates>('projects/' + project.id + '/content/updates', 'GET', undefined,
      undefined, signal)
  });
  const articles = listedArticles(updates.data);
  const nothingToUpdate = updates.isSuccess && !articles.length;
  function toggle(articleId: string) {
    if (open === articleId) {
      setOpen(null);
      return;
    }
    setOpen(articleId);
  }
  return (
    <section className="panel" id="updates">
      <div className="panel-title">
        <h2>Articles to update</h2>
        {updates.data && <span className="counter">{articles.length}</span>}
      </div>
      <p className={submissionStyles.intro}>
        Published articles that could link to pages found after they went out, and articles whose clicks from Google
        fell. A new version goes through approval again before it replaces the published one.
      </p>
      <ErrorMessage error={updates.error} />
      {updates.isPending && <p role="status">Loading the articles to update…</p>}
      {nothingToUpdate && (
        <Empty title="Nothing to update">
          <p>
            Articles show up here when Pinler finds pages they could link to, or when their clicks fall. Clicks are read
            with the pages to link to, once Search Console is connected.
          </p>
        </Empty>
      )}
      {articles.map(article => (
        <UpdateItem key={article.articleId} project={project} article={article} open={open === article.articleId}
          onToggle={() => toggle(article.articleId)} />
      ))}
    </section>
  );
}

function UpdateItem({ project, article, open, onToggle }: {
  project: Project; article: ArticleToUpdate; open: boolean; onToggle: () => void;
}) {
  const published = publishedLine(article);
  return (
    <article className="plan-item">
      <div className={submissionStyles.row}>
        <div>
          <h3>{article.title}</h3>
          {published && <p className="muted">{published}</p>}
          {article.clicks && <p>{losingLine(article.clicks)}</p>}
        </div>
        <div className="actions">
          {article.url && <a className="text-link" href={article.url} target="_blank" rel="noreferrer">View the page</a>}
          <button className="text-button" aria-expanded={open} onClick={onToggle}>{openLabel(open)}</button>
        </div>
      </div>
      {article.pages.length > 0 && (
        <div className={styles.newerPages}>
          <p className="muted">{newerPagesLine(article.pages)}</p>
          <ul className={submissionStyles.reasons}>
            {article.pages.map(page => (
              <li key={page.url}>
                <a className="text-link" href={page.url} target="_blank" rel="noreferrer">{pageName(page)}</a>{' '}
                {sharedLine(page)}{' '}
                <CopyButton label="Copy the link" text={markdownLink(page)} />
              </li>
            ))}
          </ul>
        </div>
      )}
      {open && <ArticleDetail project={project} articleId={article.articleId} />}
    </article>
  );
}
