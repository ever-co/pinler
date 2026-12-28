'use client';
import Link from 'next/link';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { Project } from '../lib/models';
import { canCheckNow, checkingSoon, indexCheckLine, pingLine, uncheckedArticles, type ContentSite, type IndexCheck,
  type IndexKeyCheck, type IndexPing } from '../lib/publishing';
import { useArticles } from './content-articles';
import { AttemptLog, useContentSite, useSaveSite } from './content-publishing';
import { CopyButton, Empty, ErrorMessage } from './shared';
import submissionStyles from './submissions.module.css';
import styles from './content.module.css';

// Search engines that take part in IndexNow hear when an article goes live, changes or comes down.
export function Indexing({ project }: { project: Project }) {
  const site = useContentSite(project.id);
  const save = useSaveSite(project.id);
  const data = site.data;
  const noAddress = data !== undefined && !data.articleAddress;
  const canTurnOn = data !== undefined && Boolean(data.articleAddress) && !data.indexNow;
  return (
    <section className="panel" id="indexing">
      <div className="panel-title">
        <h2>Search engines</h2>
        {data?.indexNow && <span className="counter">IndexNow on</span>}
      </div>
      <p className={submissionStyles.intro}>
        With IndexNow on, Pinler tells the search engines that take part when an article goes live, changes or comes
        down, so they visit the page sooner.
      </p>
      <ErrorMessage error={site.error || save.error} />
      {site.isPending && <p role="status">Loading…</p>}
      {noAddress && (
        <Empty title="Set the article address first">
          <p>Pinler sends search engines the address of each article. Set it under <a href="#publishing">Publishing</a>.</p>
        </Empty>
      )}
      {canTurnOn && (
        <div className="actions">
          <button className="primary" disabled={save.isPending} onClick={() => save.mutate({ indexNow: true })}>
            Turn on IndexNow
          </button>
        </div>
      )}
      {data?.indexNow && <KeyFile project={project} site={data} onTurnOff={() => save.mutate({ indexNow: false })} />}
      {data?.indexNowKey && (
        <AttemptLog<IndexPing>
          queryKey={['content-index-pings', project.id]}
          listPath={'projects/' + project.id + '/content/index-pings?limit=20'}
          retryPath={pingId => 'projects/' + project.id + '/content/index-pings/' + pingId + '/retry'}
          line={pingLine}
          loading="Loading what was sent…"
          empty="Nothing sent yet. Publishing an article sends its address."
        />
      )}
      {data?.articleAddress && <GoogleChecks project={project} />}
    </section>
  );
}

interface SearchConsoleSettings {
  configured: boolean;
}

function checksPath(projectId: string) {
  return 'projects/' + projectId + '/content/index-checks';
}

function checkPath(projectId: string, articleId: string) {
  return 'projects/' + projectId + '/content/articles/' + articleId + '/index-check';
}

function checkClass(check: IndexCheck) {
  if (check.state === 'failed') return styles.blocking;
  return undefined;
}

function checkAllLabel(count: number, pending: boolean) {
  if (pending) return 'Checking…';
  if (count === 1) return 'Check the published article';
  return 'Check the ' + count + ' published articles';
}

// Search Console says whether Google indexed each article, one, three, seven and fourteen days after it goes live.
function GoogleChecks({ project }: { project: Project }) {
  const client = useQueryClient();
  const key = ['content-index-checks', project.id];
  const refresh = () => client.invalidateQueries({ queryKey: key });
  const settings = useQuery({
    queryKey: ['provider-settings', 'search-console'],
    queryFn: ({ signal }) => research<SearchConsoleSettings>('providers/search-console/settings', 'GET', undefined,
      undefined, signal)
  });
  const connected = settings.data?.configured === true;
  const checks = useQuery({
    queryKey: key,
    enabled: connected,
    queryFn: ({ signal }) => research<IndexCheck[]>(checksPath(project.id) + '?limit=100', 'GET', undefined, undefined,
      signal),
    refetchInterval: query => {
      if (checkingSoon(query.state.data)) return 3000;
      return false;
    }
  });
  const articles = useArticles(project.id);
  const ask = useMutation({
    mutationFn: (articleId: string) => research<IndexCheck>(checkPath(project.id, articleId), 'POST'),
    onSuccess: refresh
  });
  const askAll = useMutation({
    mutationFn: async (articleIds: string[]) => {
      for (const articleId of articleIds) await research<IndexCheck>(checkPath(project.id, articleId), 'POST');
    },
    onSettled: refresh
  });
  const unchecked = uncheckedArticles(articles.data ?? [], checks.data ?? []);
  const listed = checks.data !== undefined;
  const canCheckAll = connected && listed && unchecked.length > 0;
  const shown = checks.data?.slice(0, 20) ?? [];
  return (
    <article className={'plan-item ' + styles.google}>
      <div className={submissionStyles.row}>
        <div>
          <h3>Google</h3>
          {connected && (
            <p className="muted">Search Console is asked one, three, seven and fourteen days after an article goes live, until Google has it.</p>
          )}
          {settings.data && !connected && (
            <p className="muted">
              Connect Search Console under <Link className="text-link" href="/providers#provider-search-console">Workspace
              providers</Link> and Pinler asks it whether Google indexed each article you publish.
            </p>
          )}
        </div>
        {canCheckAll && (
          <div className="actions">
            <button className="text-button" disabled={askAll.isPending}
              onClick={() => askAll.mutate(unchecked.map(article => article.id))}>
              {checkAllLabel(unchecked.length, askAll.isPending)}
            </button>
          </div>
        )}
      </div>
      <ErrorMessage error={settings.error || checks.error || ask.error || askAll.error} />
      {checks.isFetching && !checks.data && <p role="status">Loading what Google knows…</p>}
      {checks.data?.length === 0 && <p className="muted">Nothing checked yet. Publishing an article starts its checks.</p>}
      {shown.length > 0 && (
        <div className={styles.detail}>
          <ul className={submissionStyles.reasons}>
            {shown.map(check => (
              <li key={check.id} className={checkClass(check)}>
                {indexCheckLine(check)}{' '}
                {check.reportUrl && (
                  <><a className="text-link" href={check.reportUrl} target="_blank" rel="noreferrer">Open in Search Console</a>{' '}</>
                )}
                {canCheckNow(check) && (
                  <button className="text-button" disabled={ask.isPending} onClick={() => ask.mutate(check.articleId)}>
                    Check now
                  </button>
                )}
              </li>
            ))}
          </ul>
        </div>
      )}
    </article>
  );
}

function KeyFile({ project, site, onTurnOff }: { project: Project; site: ContentSite; onTurnOff: () => void }) {
  const check = useMutation({
    mutationFn: () => research<IndexKeyCheck>('projects/' + project.id + '/content/site/key-check', 'POST'),
  });
  const result = check.data;
  const missing = result !== undefined && !result.found;
  return (
    <div className={styles.keyFile}>
      <p>
        Search engines act on the addresses once your site serves a text file at{' '}
        <code className={styles.address}>{site.keyLocation}</code> that holds this key:
      </p>
      <pre className={styles.preview}>{site.indexNowKey}</pre>
      <div className="actions">
        <CopyButton label="Copy the key" text={site.indexNowKey ?? ''} />
        <button className="text-button" disabled={check.isPending} onClick={() => check.mutate()}>
          {check.isPending ? 'Checking…' : 'Check the key file'}
        </button>
        <button className="text-button" onClick={onTurnOff}>Turn off</button>
      </div>
      {result && <p role="status" className={missing ? styles.blocking : 'muted'}>{result.message}</p>}
      <ErrorMessage error={check.error} />
    </div>
  );
}
