'use client';
import { useState } from 'react';
import Link from 'next/link';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { ContentSettings } from '../lib/content';
import type { Project } from '../lib/models';
import { lastReadLine, linkRefreshPeriods, markdownLink, nextReadLine, pageLine, pageName, refreshLine, refreshNotes,
  sharedLine, type LinkPage, type LinkRefresh, type LinkRefreshRecord, type LinkSuggestion } from '../lib/links';
import { contentSettingsPath, useContentSettings } from './content-settings';
import { CopyButton, Empty, ErrorMessage } from './shared';
import submissionStyles from './submissions.module.css';
import styles from './content.module.css';

const shownPages = 30;

interface NewPage {
  url: string;
  title?: string;
}

function pagesPath(projectId: string) {
  return 'projects/' + projectId + '/content/link-pages';
}

function refreshLabel(pending: boolean) {
  if (pending) return 'Reading…';
  return 'Read the sitemaps and Search Console';
}

function toggleLabel(page: LinkPage) {
  if (page.excluded) return 'Bring back';
  return 'Leave out';
}

function pageClass(page: LinkPage) {
  if (page.excluded) return 'muted';
  return undefined;
}

function newPage(form: HTMLFormElement): NewPage {
  const data = new FormData(form);
  const url = String(data.get('url') ?? '').trim();
  const title = String(data.get('title') ?? '').trim();
  if (!title) return { url };
  return { url, title };
}

// Suggestions and the articles to update read the same pages, so they are read again whenever the list changes.
function useLinkRefresh(projectId: string) {
  const client = useQueryClient();
  return () => Promise.all(['content-link-pages', 'content-link-suggestions', 'content-article', 'content-link-refreshes',
    'content-updates'].map(key => client.invalidateQueries({ queryKey: [key, projectId] })));
}

// The pages of the site that Pinler suggests, and holds articles against, when it writes or checks an article.
export function LinkPages({ project }: { project: Project }) {
  const [showAll, setShowAll] = useState(false);
  const settled = useLinkRefresh(project.id);
  const pages = useQuery({
    queryKey: ['content-link-pages', project.id],
    queryFn: ({ signal }) => research<LinkPage[]>(pagesPath(project.id) + '?limit=200', 'GET', undefined, undefined, signal)
  });
  const refresh = useMutation({
    mutationFn: () => research<LinkRefresh>(pagesPath(project.id) + '/refresh', 'POST'),
    onSuccess: settled
  });
  const add = useMutation({
    mutationFn: (page: NewPage) => research<LinkPage>(pagesPath(project.id), 'POST', page),
    onSuccess: settled
  });
  const toggle = useMutation({
    mutationFn: (page: LinkPage) => research<LinkPage>(pagesPath(project.id) + '/' + page.id, 'PATCH',
      { excluded: !page.excluded }),
    onSuccess: settled
  });
  const list = pages.data ?? [];
  const hidden = list.length - shownPages;
  const canShowMore = !showAll && hidden > 0;
  let shown = list;
  if (!showAll) shown = list.slice(0, shownPages);
  return (
    <section className="panel" id="links">
      <div className="panel-title">
        <h2>Pages to link to</h2>
        {pages.data && <span className="counter">{list.length}</span>}
      </div>
      <p className={submissionStyles.intro}>
        When Pinler writes or checks an article, it suggests the pages of your site that fit it, along with your
        published articles. A page you leave out is never suggested.
      </p>
      <div className="actions">
        <button className="primary" disabled={refresh.isPending} onClick={() => refresh.mutate()}>
          {refreshLabel(refresh.isPending)}
        </button>
      </div>
      {refresh.data && <RefreshResult result={refresh.data} />}
      {!refresh.data && <LastRead project={project} />}
      <ReadSchedule project={project} />
      <ErrorMessage error={pages.error || refresh.error || toggle.error} />
      {pages.isPending && <p role="status">Loading the pages…</p>}
      {pages.data?.length === 0 && (
        <Empty title="No pages yet">
          <p>Read your sitemaps to list the pages of your site, or add the ones articles should link to.</p>
        </Empty>
      )}
      {shown.length > 0 && (
        <div className={styles.detail}>
          <ul className={submissionStyles.reasons}>
            {shown.map(page => (
              <li key={page.id} className={pageClass(page)}>
                <a className="text-link" href={page.url} target="_blank" rel="noreferrer">{pageName(page)}</a>{' '}
                {pageLine(page)}{' '}
                <button className="text-button" disabled={toggle.isPending} onClick={() => toggle.mutate(page)}>
                  {toggleLabel(page)}
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
      {canShowMore && (
        <button className="text-button" onClick={() => setShowAll(true)}>Show the other {hidden} pages</button>
      )}
      <details className={styles.add}>
        <summary>Add a page</summary>
        <form onSubmit={event => {
          event.preventDefault();
          const form = event.currentTarget;
          add.mutate(newPage(form), { onSuccess: () => form.reset() });
        }}>
          <label>Address on your site
            <input name="url" type="url" required maxLength={2048} placeholder={'https://' + project.domain + '/pricing'} />
          </label>
          <label>Name <span className="optional">Optional</span>
            <input name="title" maxLength={300} placeholder="Pricing" />
          </label>
          <ErrorMessage error={add.error} />
          <div className="actions">
            <button className="primary" disabled={add.isPending}>{addLabel(add.isPending)}</button>
          </div>
        </form>
      </details>
    </section>
  );
}

function addLabel(pending: boolean) {
  if (pending) return 'Adding…';
  return 'Add page';
}

function RefreshResult({ result }: { result: LinkRefresh }) {
  const notes = refreshNotes(result);
  return (
    <div className={styles.detail} role="status">
      <p className="muted">{refreshLine(result)}</p>
      {notes.length > 0 && <p className="muted">{notes.join(' ')}</p>}
      {!result.searchConsole.connected && (
        <p className="muted">
          Connect Search Console under <Link className="text-link" href="/providers#provider-search-console">Workspace
          providers</Link> to add the pages Google shows most.
        </p>
      )}
    </div>
  );
}

function LastRead({ project }: { project: Project }) {
  const reads = useQuery({
    queryKey: ['content-link-refreshes', project.id],
    queryFn: ({ signal }) => research<LinkRefreshRecord[]>('projects/' + project.id + '/content/link-refreshes?limit=1',
      'GET', undefined, undefined, signal)
  });
  const [last] = reads.data ?? [];
  if (reads.error) return <ErrorMessage error={reads.error} />;
  if (!last) return null;
  return (
    <div className={styles.detail}>
      <p className="muted">{lastReadLine(last)}</p>
    </div>
  );
}

// Saved with the content settings; a scheduled read runs the same read as the button.
function ReadSchedule({ project }: { project: Project }) {
  const client = useQueryClient();
  const settings = useContentSettings(project.id);
  const save = useMutation({
    mutationFn: (days: number) => research<ContentSettings>(contentSettingsPath(project.id), 'PUT',
      { linkRefreshDays: days }),
    onSuccess: saved => client.setQueryData(['content-settings', project.id], saved)
  });
  if (!settings.data) return null;
  const next = nextReadLine(settings.data.linkRefreshDays, settings.data.linkRefreshDueAt);
  return (
    <div className={styles.schedule}>
      <label className="inline-select">Read again
        <select value={settings.data.linkRefreshDays} disabled={save.isPending}
          onChange={event => save.mutate(Number(event.target.value))}>
          {linkRefreshPeriods.map(([days, label]) => <option key={days} value={days}>{label}</option>)}
        </select>
      </label>
      {next && <p className="muted">{next}</p>}
      <ErrorMessage error={save.error} />
    </div>
  );
}

// Pages of the site that fit this article and that it does not link to yet, ready to paste.
export function LinkSuggestions({ project, articleId }: { project: Project; articleId: string }) {
  const suggestions = useQuery({
    queryKey: ['content-link-suggestions', project.id, articleId],
    queryFn: ({ signal }) => research<LinkSuggestion[]>('projects/' + project.id + '/content/articles/' + articleId
      + '/link-suggestions', 'GET', undefined, undefined, signal)
  });
  const list = suggestions.data ?? [];
  if (suggestions.error) return <ErrorMessage error={suggestions.error} />;
  if (!list.length) return null;
  return (
    <div>
      <h3>Pages it could link to</h3>
      <ul className={submissionStyles.reasons}>
        {list.map(suggestion => (
          <li key={suggestion.url}>
            <a className="text-link" href={suggestion.url} target="_blank" rel="noreferrer">{pageName(suggestion)}</a>{' '}
            {sharedLine(suggestion)}{' '}
            <CopyButton label="Copy the link" text={markdownLink(suggestion)} />
          </li>
        ))}
      </ul>
    </div>
  );
}
