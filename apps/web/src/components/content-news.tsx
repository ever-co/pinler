'use client';
import { useState } from 'react';
import Link from 'next/link';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { ContentHeadline } from '../lib/content';
import { capableProvider, isActive, safeUrl, type Project, type Provider, type Run } from '../lib/models';
import {
  defaultNewsQuery, newsCapability, newsOptionsPath, newsQueryMaxLength, sourcedHeadlinesPath, storyFacts, storyRefusal,
  type NewsOption, type NewsOptions,
} from '../lib/news';
import { Empty, ErrorMessage } from './shared';
import submissionStyles from './submissions.module.css';
import styles from './content.module.css';

function NewsStory({ project, runId, story }: { project: Project; runId: string; story: NewsOption }) {
  const client = useQueryClient();
  const plan = useMutation({
    mutationFn: () => research<ContentHeadline>(sourcedHeadlinesPath(project.id), 'POST', { run: runId, url: story.url }),
    onSuccess: () => Promise.all([
      client.invalidateQueries({ queryKey: ['content-news-options', project.id, runId] }),
      client.invalidateQueries({ queryKey: ['content-queue', project.id] }),
    ])
  });
  const refused = storyRefusal(story);
  const facts = storyFacts(story);
  const address = safeUrl(story.url);
  return (
    <li className="plan-item">
      <div className={submissionStyles.row}>
        <div>
          <h3>{story.title}</h3>
          <p className="muted">
            {facts && <>{facts}. </>}
            {address && <a className="text-link" href={address} target="_blank" rel="noreferrer">Read the story</a>}
          </p>
          {refused && <p className="muted">{refused}</p>}
        </div>
        {!refused && (
          <div className="actions">
            <button disabled={plan.isPending} onClick={() => plan.mutate()}>
              {plan.isPending ? 'Planning…' : 'Plan an article'}
            </button>
          </div>
        )}
      </div>
      <ErrorMessage error={plan.error} />
    </li>
  );
}

function NewsSearch({ project, provider, query }: { project: Project; provider: Provider; query: string }) {
  const [runId, setRunId] = useState<string | null>(null);
  const start = useMutation({
    mutationFn: (words: string) => research<Run>('projects/' + project.id + '/runs', 'POST',
      { providerId: provider.id, capability: newsCapability, input: { query: words, order: 'newest first' } },
      crypto.randomUUID()),
    onSuccess: run => setRunId(run.id)
  });
  const run = useQuery({
    queryKey: ['content-news-run', project.id, runId],
    enabled: runId !== null,
    queryFn: ({ signal }) => research<Run>('projects/' + project.id + '/runs/' + runId, 'GET', undefined, undefined, signal),
    refetchInterval: current => {
      const status = current.state.data?.status;
      if (current.state.error) return false;
      if (status && !isActive(status)) return false;
      return 1500;
    }
  });
  const finished = run.data?.status === 'completed';
  const options = useQuery({
    queryKey: ['content-news-options', project.id, runId],
    enabled: finished,
    queryFn: ({ signal }) => research<NewsOptions>(newsOptionsPath(project.id, runId!), 'GET', undefined, undefined, signal)
  });
  const searching = start.isPending || (run.data !== undefined && isActive(run.data.status));
  const failed = run.data?.status === 'failed';
  const stories = options.data?.stories ?? [];
  const nothingFound = options.data !== undefined && stories.length === 0;
  return (
    <div className={styles.coverSearch}>
      <form className={styles.coverQuery} onSubmit={event => {
        event.preventDefault();
        const typed = String(new FormData(event.currentTarget).get('query') ?? '').trim();
        start.mutate(typed || query);
      }}>
        <label>Words to search the news for
          <input name="query" maxLength={newsQueryMaxLength} placeholder={query} />
        </label>
        <button disabled={searching}>Find news</button>
      </form>
      <p className="muted">Newest stories first. Each search uses one research run of {provider.name}.</p>
      <ErrorMessage error={start.error || run.error || options.error} />
      {searching && <p role="status">Searching the news…</p>}
      {failed && <ErrorMessage error={new Error(run.data?.error ?? 'The news search failed. Try again.')} />}
      {options.isFetching && !options.data && <p role="status">Loading the stories…</p>}
      {nothingFound && <p className="muted">No story matches. Try other words.</p>}
      {stories.length > 0 && runId && (
        <ul className={styles.queue} aria-label="News stories found">
          {stories.map(story => <NewsStory key={story.url} project={project} runId={runId} story={story} />)}
        </ul>
      )}
    </div>
  );
}

// A news article reports on one story: Pinler reads the story when it writes, and holds the article until it links it.
export function NewsStories({ project, cover }: { project: Project; cover: string[] }) {
  const providers = useQuery({
    queryKey: ['providers'],
    queryFn: ({ signal }) => research<Provider[]>('providers', 'GET', undefined, undefined, signal)
  });
  const provider = capableProvider(providers.data ?? [], newsCapability);
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>News stories</h2>
      </div>
      <p className="muted">
        Plan an article about a recent story. Pinler writes it from the story, in its own words, with a link to it.
      </p>
      <ErrorMessage error={providers.error} />
      {providers.isPending && <p role="status">Loading providers…</p>}
      {provider && <NewsSearch project={project} provider={provider} query={defaultNewsQuery(cover, project.name)} />}
      {providers.data && !provider && (
        <div className={styles.coverSearch}>
          <Empty title="No news search connected">
            <p>
              To find news, connect a provider that can search it, such as SerpApi, under <Link className="text-link"
                href="/providers">Workspace providers</Link>.
            </p>
          </Empty>
        </div>
      )}
    </section>
  );
}
