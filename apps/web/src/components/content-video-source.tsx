'use client';
import { useState } from 'react';
import Link from 'next/link';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { ContentHeadline } from '../lib/content';
import { capableProvider, isActive, safeUrl, type Project, type Provider, type Run } from '../lib/models';
import { sourcedHeadlinesPath, storyRefusal } from '../lib/news';
import { transcriptCapability, transcriptFacts, transcriptOptionPath, type TranscriptOption } from '../lib/video-articles';
import { Empty, ErrorMessage } from './shared';
import submissionStyles from './submissions.module.css';
import styles from './content.module.css';

function ReadVideo({ project, option }: { project: Project; option: TranscriptOption }) {
  const client = useQueryClient();
  const plan = useMutation({
    mutationFn: () => research<ContentHeadline>(sourcedHeadlinesPath(project.id), 'POST',
      { run: option.runId, url: option.url }),
    onSuccess: () => Promise.all([
      client.invalidateQueries({ queryKey: ['content-transcript-option', project.id, option.runId] }),
      client.invalidateQueries({ queryKey: ['content-queue', project.id] }),
    ])
  });
  const refused = storyRefusal(option);
  const address = safeUrl(option.url);
  let planLabel = 'Plan an article';
  if (plan.isPending) planLabel = 'Planning…';
  return (
    <ul className={styles.queue} aria-label="Video read">
      <li className="plan-item">
        <div className={submissionStyles.row}>
          <div>
            <h3>{option.title}</h3>
            <p className="muted">
              {transcriptFacts(option)}.{' '}
              {address && <a className="text-link" href={address} target="_blank" rel="noreferrer">Watch the video</a>}
            </p>
            {refused && <p className="muted">{refused}</p>}
          </div>
          {!refused && (
            <div className="actions">
              <button disabled={plan.isPending} onClick={() => plan.mutate()}>{planLabel}</button>
            </div>
          )}
        </div>
        <ErrorMessage error={plan.error} />
      </li>
    </ul>
  );
}

function VideoReading({ project, provider }: { project: Project; provider: Provider }) {
  const [runId, setRunId] = useState<string | null>(null);
  const start = useMutation({
    mutationFn: (video: string) => research<Run>('projects/' + project.id + '/runs', 'POST',
      { providerId: provider.id, capability: transcriptCapability, input: { video } }, crypto.randomUUID()),
    onSuccess: run => setRunId(run.id)
  });
  const run = useQuery({
    queryKey: ['content-transcript-run', project.id, runId],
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
  const option = useQuery({
    queryKey: ['content-transcript-option', project.id, runId],
    enabled: finished,
    queryFn: ({ signal }) => research<TranscriptOption>(transcriptOptionPath(project.id, runId!), 'GET', undefined, undefined,
      signal)
  });
  const reading = start.isPending || (run.data !== undefined && isActive(run.data.status));
  const failed = run.data?.status === 'failed';
  return (
    <div className={styles.coverSearch}>
      <form className={styles.coverQuery} onSubmit={event => {
        event.preventDefault();
        start.mutate(String(new FormData(event.currentTarget).get('video') ?? '').trim());
      }}>
        <label>YouTube video address
          <input name="video" type="url" required maxLength={2000} placeholder="https://www.youtube.com/watch?v=" />
        </label>
        <button disabled={reading}>Read the video</button>
      </form>
      <p className="muted">Pinler reads the captions. Each reading uses one research run of {provider.name}.</p>
      <ErrorMessage error={start.error || run.error || option.error} />
      {reading && <p role="status">Reading the video…</p>}
      {failed && <ErrorMessage error={new Error(run.data?.error ?? 'Pinler could not read this video. Try again.')} />}
      {option.isFetching && !option.data && <p role="status">Loading the video…</p>}
      {option.data && <ReadVideo project={project} option={option.data} />}
    </div>
  );
}

// An article from a video takes its facts from what the video says and shows the video, which the checks hold it to.
export function VideoSource({ project }: { project: Project }) {
  const providers = useQuery({
    queryKey: ['providers'],
    queryFn: ({ signal }) => research<Provider[]>('providers', 'GET', undefined, undefined, signal)
  });
  const provider = capableProvider(providers.data ?? [], transcriptCapability);
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>From a video</h2>
      </div>
      <p className="muted">
        Plan an article from what a YouTube video says. Pinler writes it in its own words and shows the video in it.
      </p>
      <ErrorMessage error={providers.error} />
      {providers.isPending && <p role="status">Loading providers…</p>}
      {provider && <VideoReading project={project} provider={provider} />}
      {providers.data && !provider && (
        <div className={styles.coverSearch}>
          <Empty title="No video reading connected">
            <p>
              To read videos, connect a provider that can read YouTube captions, such as SerpApi, under <Link
                className="text-link" href="/providers">Workspace providers</Link>.
            </p>
          </Empty>
        </div>
      )}
    </section>
  );
}
