'use client';
import { useState } from 'react';
import Link from 'next/link';
import { useMutation, useQuery } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { ContentArticle } from '../lib/content';
import { capableProvider, isActive, type Project, type Provider, type Run } from '../lib/models';
import {
  articleSections, endOfArticle, includesVideo, videoCapability, videoFacts, videoLine, videoLookupPath, videoOptionsPath,
  videoQueryMaxLength, withVideo, type VideoOption, type VideoOptions,
} from '../lib/videos';
import { ErrorMessage } from './shared';
import styles from './content.module.css';

type Saved = (article: ContentArticle) => Promise<void>;

function refusal(video: VideoOption, article: ContentArticle) {
  if (video.excludedCompetitor) return 'From or about ' + video.excludedCompetitor + ', which the content settings exclude.';
  if (includesVideo(article.markdown, video)) return 'Already in the article.';
  return null;
}

function ChosenVideo({ video, article, path, onSaved }: {
  video: VideoOption; article: ContentArticle; path: string; onSaved: Saved;
}) {
  const sections = articleSections(article.markdown);
  let firstPlace = endOfArticle;
  if (sections.length) firstPlace = 0;
  const [place, setPlace] = useState(firstPlace);
  const add = useMutation({
    mutationFn: () => research<ContentArticle>(path, 'PATCH', { revision: article.revision, origin: 'manual',
      markdown: withVideo(article.markdown, videoLine(video), place) }),
    onSuccess: onSaved
  });
  const refused = refusal(video, article);
  const facts = videoFacts(video);
  return (
    <form className={styles.coverChoice} onSubmit={event => {
      event.preventDefault();
      add.mutate();
    }}>
      <p className="muted">
        {video.title}{facts && <>, {facts}</>}.{' '}
        <a className="text-link" href={video.address} target="_blank" rel="noreferrer">Watch on YouTube</a>
      </p>
      {refused && <p className="muted">{refused}</p>}
      <label className={styles.videoPlace}>Place
        <select value={place} onChange={event => setPlace(Number(event.currentTarget.value))}>
          {sections.map((heading, index) => <option key={index} value={index}>After &ldquo;{heading}&rdquo;</option>)}
          <option value={endOfArticle}>At the end of the article</option>
        </select>
      </label>
      <ErrorMessage error={add.error} />
      <div className="actions">
        <button className="primary" disabled={add.isPending || refused !== null}>
          {add.isPending ? 'Adding the video…' : 'Add to the article'}
        </button>
        <span className="muted">Adding a video is a new version, so the article needs approval again.</span>
      </div>
    </form>
  );
}

function VideoGrid({ videos, chosen, article, onChoose }: {
  videos: VideoOption[]; chosen: VideoOption | null; article: ContentArticle; onChoose: (video: VideoOption) => void;
}) {
  return (
    <ul className={styles.videoGrid}>
      {videos.map(video => {
        const refused = refusal(video, article);
        return (
          <li key={video.videoId}>
            <button type="button" className={styles.videoOption} aria-pressed={chosen?.videoId === video.videoId}
              disabled={video.excludedCompetitor !== null} title={refused ?? undefined} onClick={() => onChoose(video)}>
              <img src={video.thumbnail} width={320} height={180} alt="" loading="lazy" />
              <span>{video.title}</span>
              <span className="muted">{videoFacts(video)}</span>
              {refused && <span className="muted">{refused}</span>}
            </button>
          </li>
        );
      })}
    </ul>
  );
}

function VideoSearch({ project, article, provider, onChoose, chosen }: {
  project: Project; article: ContentArticle; provider: Provider; chosen: VideoOption | null;
  onChoose: (video: VideoOption) => void;
}) {
  const [runId, setRunId] = useState<string | null>(null);
  const start = useMutation({
    mutationFn: (query: string) => research<Run>('projects/' + project.id + '/runs', 'POST',
      { providerId: provider.id, capability: videoCapability, input: { query } }, crypto.randomUUID()),
    onSuccess: run => setRunId(run.id)
  });
  const run = useQuery({
    queryKey: ['content-video-run', project.id, runId],
    enabled: runId !== null,
    queryFn: ({ signal }) => research<Run>('projects/' + project.id + '/runs/' + runId, 'GET', undefined, undefined, signal),
    refetchInterval: query => {
      const status = query.state.data?.status;
      if (query.state.error) return false;
      if (status && !isActive(status)) return false;
      return 1500;
    }
  });
  const finished = run.data?.status === 'completed';
  const options = useQuery({
    queryKey: ['content-video-options', project.id, runId],
    enabled: finished,
    queryFn: ({ signal }) => research<VideoOptions>(videoOptionsPath(project.id, runId!), 'GET', undefined, undefined, signal)
  });
  const searching = start.isPending || (run.data !== undefined && isActive(run.data.status));
  const failed = run.data?.status === 'failed';
  const videos = options.data?.videos ?? [];
  const nothingFound = options.data !== undefined && videos.length === 0;
  return (
    <div className={styles.coverSearch}>
      <form className={styles.coverQuery} onSubmit={event => {
        event.preventDefault();
        const typed = String(new FormData(event.currentTarget).get('query') ?? '').trim();
        start.mutate(typed || article.headline.keyword || article.title);
      }}>
        <label>Words to search for
          <input name="query" maxLength={videoQueryMaxLength} placeholder={article.headline.keyword || article.title} />
        </label>
        <button disabled={searching}>Search videos</button>
      </form>
      <p className="muted">Each search uses one research run of {provider.name}.</p>
      <ErrorMessage error={start.error || run.error || options.error} />
      {searching && <p role="status">Searching YouTube…</p>}
      {failed && <ErrorMessage error={new Error(run.data?.error ?? 'The video search failed. Try again.')} />}
      {options.isFetching && !options.data && <p role="status">Loading the videos…</p>}
      {nothingFound && <p className="muted">No video matches. Try other words.</p>}
      {videos.length > 0 && <VideoGrid videos={videos} chosen={chosen} article={article} onChoose={onChoose} />}
    </div>
  );
}

function PastedVideo({ project, onFound }: { project: Project; onFound: (video: VideoOption) => void }) {
  const lookup = useMutation({
    mutationFn: (address: string) => research<VideoOption>(videoLookupPath(project.id, address)),
    onSuccess: onFound
  });
  return (
    <>
      <form className={styles.coverQuery} onSubmit={event => {
        event.preventDefault();
        lookup.mutate(String(new FormData(event.currentTarget).get('address') ?? ''));
      }}>
        <label>Or paste a YouTube address
          <input name="address" type="url" required maxLength={2000} placeholder="https://www.youtube.com/watch?v=" />
        </label>
        <button disabled={lookup.isPending}>{lookup.isPending ? 'Reading…' : 'Use this video'}</button>
      </form>
      <ErrorMessage error={lookup.error} />
    </>
  );
}

function VideoFinder({ project, article, path, onSaved }: {
  project: Project; article: ContentArticle; path: string; onSaved: Saved;
}) {
  const [chosen, setChosen] = useState<VideoOption | null>(null);
  const providers = useQuery({
    queryKey: ['providers'],
    queryFn: ({ signal }) => research<Provider[]>('providers', 'GET', undefined, undefined, signal)
  });
  const provider = capableProvider(providers.data ?? [], videoCapability);
  return (
    <div className={styles.coverSearch}>
      <ErrorMessage error={providers.error} />
      {providers.isPending && <p role="status">Loading providers…</p>}
      {provider && (
        <VideoSearch project={project} article={article} provider={provider} chosen={chosen} onChoose={setChosen} />
      )}
      {providers.data && !provider && (
        <p className="muted">
          To search for videos, connect a provider that can, such as SerpApi, under <Link className="text-link"
            href="/providers">Workspace providers</Link>. You can still paste the address of a video.
        </p>
      )}
      <PastedVideo project={project} onFound={setChosen} />
      {chosen && <ChosenVideo key={chosen.videoId} video={chosen} article={article} path={path} onSaved={onSaved} />}
    </div>
  );
}

// A video goes in the article as a line of its own, which sites show as a player.
export function ArticleVideosPanel({ project, article, path, onSaved }: {
  project: Project; article: ContentArticle; path: string; onSaved: Saved;
}) {
  const [finding, setFinding] = useState(false);
  const closeAndSave = async (saved: ContentArticle) => {
    setFinding(false);
    await onSaved(saved);
  };
  return (
    <div>
      <h3>Videos</h3>
      {!finding && <p className="muted">Add a YouTube video where it helps the reader. Sites show it as a player.</p>}
      <div className="actions">
        <button className="text-button" aria-expanded={finding} onClick={() => setFinding(!finding)}>
          {finding ? 'Close the video search' : 'Add a video'}
        </button>
      </div>
      {finding && <VideoFinder project={project} article={article} path={path} onSaved={closeAndSave} />}
    </div>
  );
}
