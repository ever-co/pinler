'use client';
import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ApiError, collectPages, research } from '../lib/client';
import { safeUrl, type Project } from '../lib/models';
import {
  beingWritten, contentPeriods, evidenceLine, externalLinksLabel, finishedWriting, headlineLines, listFrom, paceLabel, skippedLine,
  reportsOn, sourceLinkLabel, suggestionsResult, type AddedHeadlines, type ContentHeadline, type HeadlineSource,
  type ContentPeriod, type ContentQueue, type ContentSettings, type ContentSuggestions, type QueuedHeadline,
} from '../lib/content';
import { Empty, ErrorMessage, ProjectLink } from './shared';
import { Articles, NewArticle } from './content-articles';
import { Indexing } from './content-indexing';
import { LinkPages } from './content-links';
import { NewsStories } from './content-news';
import { VideoSource } from './content-video-source';
import { PageSets } from './content-page-sets';
import { Publishing } from './content-publishing';
import { CmsConnections } from './content-cms';
import { ContentExportPanel } from './content-export';
import { contentSettingsPath, useContentSettings } from './content-settings';
import { ArticlesToUpdate } from './content-updates';
import { Repository } from './content-repository';
import { WriteWithPinler, WritingStatus } from './content-writing';
import submissionStyles from './submissions.module.css';
import styles from './content.module.css';

type Props = { project: Project; base: string };
type HeadlineChange = { headline?: string; slug?: string; brief?: string | null; prioritized?: boolean };

function useContentRefresh(projectId: string) {
  const client = useQueryClient();
  return () => Promise.all(['content-queue', 'content-suggested']
    .map(key => client.invalidateQueries({ queryKey: [key, projectId] })));
}

export function Content({ project, base }: Props) {
  const root = 'projects/' + project.id + '/content';
  const settings = useContentSettings(project.id);
  const client = useQueryClient();
  const queue = useQuery({
    queryKey: ['content-queue', project.id],
    queryFn: async ({ signal }) => {
      const before = client.getQueryData<ContentQueue>(['content-queue', project.id]);
      const next = await research<ContentQueue>(root + '/queue?limit=200', 'GET', undefined, undefined, signal);
      // A headline that stopped being written left a draft, or a failure, behind.
      if (finishedWriting(before, next)) void client.invalidateQueries({ queryKey: ['content-articles', project.id] });
      return next;
    },
    refetchInterval: query => {
      if (beingWritten(query.state.data).length) return 3000;
      return false;
    }
  });
  return (
    <div className="stack">
      <SettingsPanel project={project} settings={settings.data ?? null} loading={settings.isPending} error={settings.error} />
      {queue.data && <CountsBand queue={queue.data} />}
      <Suggestions project={project} base={base} />
      <NewsStories project={project} cover={settings.data?.cover ?? []} />
      <VideoSource project={project} />
      <PageSets project={project} />
      <Queue project={project} base={base} queue={queue.data ?? null} loading={queue.isPending} error={queue.error} />
      <Articles project={project} />
      <LinkPages project={project} />
      <ArticlesToUpdate project={project} />
      <Publishing project={project} />
      <Indexing project={project} />
      <Repository project={project} />
      <CmsConnections project={project} />
      <ContentExportPanel project={project} />
    </div>
  );
}

function SettingsPanel({ project, settings, loading, error }: {
  project: Project; settings: ContentSettings | null; loading: boolean; error: unknown;
}) {
  const client = useQueryClient();
  const refresh = useContentRefresh(project.id);
  const [editing, setEditing] = useState(false);
  const save = useMutation({
    mutationFn: (body: Partial<ContentSettings>) =>
      research<ContentSettings>(contentSettingsPath(project.id), 'PUT', body),
    onSuccess: saved => {
      client.setQueryData(['content-settings', project.id], saved);
      setEditing(false);
      void refresh();
    }
  });
  const neverSaved = settings?.revision === 0;
  const open = editing || neverSaved;
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>What the articles cover</h2>
        {settings && !open && <button className="text-button" onClick={() => setEditing(true)}>Edit settings</button>}
      </div>
      <ErrorMessage error={error} />
      {loading && <p role="status">Loading content settings…</p>}
      {neverSaved && !editing && (
        <p className={submissionStyles.intro}>
          Say who the articles are for and what they cover. Suggestions and the writing queue follow these settings.
        </p>
      )}
      {settings && open && (
        <SettingsForm settings={settings} pending={save.isPending} error={save.error}
          onCancel={neverSaved ? undefined : () => setEditing(false)} onSave={body => save.mutate(body)} />
      )}
      {settings && !open && (
        <dl className="metadata">
          <div><dt>Audience</dt><dd>{settings.audience || 'Not set'}</dd></div>
          <div><dt>Covers</dt><dd>{settings.cover.join(', ') || 'Any topic'}</dd></div>
          <div><dt>Avoids</dt><dd>{settings.avoid.join(', ') || 'Nothing'}</dd></div>
          <div><dt>Never names</dt><dd>{settings.excludedCompetitors.join(', ') || 'Nobody'}</dd></div>
          <div><dt>Pace</dt><dd>{paceLabel(settings.paceCount, settings.pacePeriod)}</dd></div>
          <div><dt>Autopilot</dt><dd>{settings.autopilot ? 'Suggestions go straight to the queue' : 'You schedule each suggestion'}</dd></div>
          <div><dt>Links to other sites</dt><dd>{externalLinksLabel(settings)}</dd></div>
        </dl>
      )}
    </section>
  );
}

function SettingsForm({ settings, pending, error, onSave, onCancel }: {
  settings: ContentSettings; pending: boolean; error: unknown;
  onSave: (body: Partial<ContentSettings>) => void; onCancel?: () => void;
}) {
  return (
    <form onSubmit={event => {
      event.preventDefault();
      const form = new FormData(event.currentTarget);
      const value = (name: string) => String(form.get(name) ?? '').trim();
      onSave({
        audience: value('audience'), cover: listFrom(value('cover')), avoid: listFrom(value('avoid')),
        excludedCompetitors: listFrom(value('excludedCompetitors')), language: value('language') || null,
        paceCount: Number(value('paceCount')), pacePeriod: value('pacePeriod') as ContentPeriod,
        autopilot: form.get('autopilot') === 'on',
        nofollowExternalLinks: form.get('nofollowExternalLinks') === 'on',
        followedDomains: listFrom(value('followedDomains')),
      });
    }}>
      <label>Who the articles are for
        <textarea name="audience" rows={2} maxLength={2000} defaultValue={settings.audience}
          placeholder="Owners of small hair salons who book clients online." />
      </label>
      <div className="form-row">
        <label>Topics to cover <span className="optional">Comma separated</span>
          <input name="cover" defaultValue={settings.cover.join(', ')} placeholder="bookings, no-shows, deposits" />
        </label>
        <label>Topics to avoid <span className="optional">Comma separated</span>
          <input name="avoid" defaultValue={settings.avoid.join(', ')} placeholder="medical advice" />
        </label>
      </div>
      <div className="form-row">
        <label>Competitors never to name <span className="optional">Names or domains</span>
          <input name="excludedCompetitors" defaultValue={settings.excludedCompetitors.join(', ')} />
        </label>
        <label>Language <span className="optional">Empty follows the project</span>
          <input name="language" maxLength={6} pattern="[a-z]{2,3}(-[A-Z]{2})?" defaultValue={settings.language ?? ''}
            placeholder="en" />
        </label>
      </div>
      <div className="form-row">
        <label>Articles to write <span className="optional">0 writes nothing on its own</span>
          <input name="paceCount" type="number" min={0} max={100} required defaultValue={settings.paceCount} />
        </label>
        <label>Every
          <select name="pacePeriod" defaultValue={settings.pacePeriod}>
            {contentPeriods.map(([id, label]) => <option key={id} value={id}>{label}</option>)}
          </select>
        </label>
      </div>
      <label className="check"><input name="autopilot" type="checkbox" defaultChecked={settings.autopilot} />
        Put new suggestions straight in the writing queue</label>
      <label className="check"><input name="nofollowExternalLinks" type="checkbox"
        defaultChecked={settings.nofollowExternalLinks} />
        Mark links to other sites nofollow</label>
      <label>Sites whose links stay followed <span className="optional">Domains, comma separated</span>
        <input name="followedDomains" defaultValue={settings.followedDomains.join(', ')} placeholder="example.org" />
      </label>
      <ErrorMessage error={error} />
      <div className="actions">
        <button className="primary" disabled={pending}>{pending ? 'Saving…' : 'Save settings'}</button>
        {onCancel && <button type="button" className="text-button" onClick={onCancel}>Cancel</button>}
      </div>
    </form>
  );
}

function CountsBand({ queue }: { queue: ContentQueue }) {
  const counts = [['Suggested', queue.counts.suggested], ['Scheduled', queue.counts.scheduled],
    ['Prioritized', queue.counts.prioritized], ['Written', queue.counts.written], ['Declined', queue.counts.declined]] as const;
  return (
    <dl className={submissionStyles.band} aria-label="Content plan">
      {counts.map(([label, count]) => <div key={label}><dt>{label}</dt><dd>{count}</dd></div>)}
    </dl>
  );
}

function Suggestions({ project, base }: Props) {
  const refresh = useContentRefresh(project.id);
  const root = 'projects/' + project.id + '/content';
  const [result, setResult] = useState<string | null>(null);
  const list = useQuery({
    queryKey: ['content-suggested', project.id],
    queryFn: ({ signal }) => collectPages<ContentHeadline>(root + '/headlines?state=suggested', signal)
  });
  const suggest = useMutation({
    mutationFn: () => research<ContentSuggestions>(root + '/suggestions', 'POST', {}),
    onSuccess: async suggestions => {
      setResult(suggestionsResult(suggestions));
      await refresh();
    }
  });
  const decide = useMutation({
    mutationFn: ({ id, action }: { id: string; action: 'schedule' | 'decline' }) =>
      research<ContentHeadline>(root + '/headlines/' + id + '/' + action, 'POST', {}),
    onSuccess: refresh
  });
  const needsResearch = suggest.error instanceof ApiError && suggest.error.status === 409;
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>Suggested headlines</h2>
        <button disabled={suggest.isPending} onClick={() => suggest.mutate()}>
          {suggest.isPending ? 'Reading research…' : 'Suggest from research'}
        </button>
      </div>
      <ErrorMessage error={list.error || suggest.error || decide.error} />
      {needsResearch && (
        <p><ProjectLink base={base} route="research">Start keyword research</ProjectLink></p>
      )}
      {result && <p role="status" className="muted">{result}</p>}
      {list.isPending && <p role="status">Loading suggestions…</p>}
      {list.data?.length === 0 && (
        <Empty title="No suggestion waiting">
          <p>Pinler suggests headlines from the queries in your keyword research, the ones with the most searches for the effort first.</p>
        </Empty>
      )}
      {list.data?.map(item => (
        <article className="plan-item" key={item.id}>
          <div className={submissionStyles.row}>
            <div>
              <h3>{item.headline}</h3>
              <p className="muted">{evidenceLine(item.evidence) ?? item.slug}</p>
            </div>
            <div className="actions">
              <button disabled={decide.isPending} onClick={() => decide.mutate({ id: item.id, action: 'schedule' })}>Schedule</button>
              <button className="text-button" disabled={decide.isPending}
                onClick={() => decide.mutate({ id: item.id, action: 'decline' })}>Decline</button>
            </div>
          </div>
        </article>
      ))}
    </section>
  );
}

function Queue({ project, base, queue, loading, error }: {
  project: Project; base: string; queue: ContentQueue | null; loading: boolean; error: unknown;
}) {
  const [editing, setEditing] = useState<string | null>(null);
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>Writing queue</h2>
        {queue && <span className="counter">{paceLabel(queue.pace.count, queue.pace.period)}</span>}
      </div>
      <ErrorMessage error={error} />
      {loading && <p role="status">Loading the writing queue…</p>}
      <AddHeadlines project={project} />
      {queue?.items.length === 0 && (
        <Empty title="The queue is empty">
          <p>Schedule a suggestion or add your own headlines. Articles are written in this order.</p>
        </Empty>
      )}
      <ol className={styles.queue}>
        {queue?.items.map(item => (
          <QueueItem key={item.id} project={project} base={base} item={item} editing={editing === item.id}
            onEdit={open => setEditing(open ? item.id : null)} />
        ))}
      </ol>
    </section>
  );
}

function AddHeadlines({ project }: { project: Project }) {
  const refresh = useContentRefresh(project.id);
  const [skipped, setSkipped] = useState<AddedHeadlines['skipped']>([]);
  const add = useMutation({
    mutationFn: (headlines: string[]) => research<AddedHeadlines>('projects/' + project.id + '/content/headlines', 'POST',
      { headlines: headlines.map(headline => ({ headline })) }),
    onSuccess: async added => {
      setSkipped(added.skipped);
      await refresh();
    }
  });
  return (
    <details className={styles.add}>
      <summary>Add your own headlines</summary>
      <form onSubmit={event => {
        event.preventDefault();
        const field = event.currentTarget.elements.namedItem('headlines') as HTMLTextAreaElement;
        const headlines = headlineLines(field.value);
        if (!headlines.length) return;
        add.mutate(headlines, { onSuccess: () => { field.value = ''; } });
      }}>
        <label>One headline per line
          <textarea name="headlines" rows={4} placeholder={'How to cut no-shows at a salon\nDeposit policies clients accept'} />
        </label>
        <ErrorMessage error={add.error} />
        {skipped.length > 0 && (
          <ul className={submissionStyles.reasons}>
            {skipped.map(item => <li key={item.index}>{skippedLine(item)}</li>)}
          </ul>
        )}
        <div className="actions"><button disabled={add.isPending}>{add.isPending ? 'Adding…' : 'Add to the queue'}</button></div>
      </form>
    </details>
  );
}

function StoryLine({ source }: { source: HeadlineSource }) {
  const address = safeUrl(source.url);
  return (
    <p className="muted">
      {reportsOn(source)}.{' '}
      {address && <a className="text-link" href={address} target="_blank" rel="noreferrer">{sourceLinkLabel(source)}</a>}
    </p>
  );
}

function QueueItem({ project, base, item, editing, onEdit }: {
  project: Project; base: string; item: QueuedHeadline; editing: boolean; onEdit: (open: boolean) => void;
}) {
  const refresh = useContentRefresh(project.id);
  const path = 'projects/' + project.id + '/content/headlines/' + item.id;
  const change = useMutation({
    mutationFn: (body: HeadlineChange) => research<ContentHeadline>(path, 'PATCH', body),
    onSuccess: async () => {
      onEdit(false);
      await refresh();
    }
  });
  const decline = useMutation({
    mutationFn: () => research<ContentHeadline>(path + '/decline', 'POST', {}),
    onSuccess: refresh
  });
  const [adding, setAdding] = useState(false);
  const writing = item.state === 'writing';
  const pending = change.isPending || decline.isPending;
  const toggleArticle = () => {
    onEdit(false);
    setAdding(!adding);
  };
  const toggleEdit = () => {
    setAdding(false);
    onEdit(!editing);
  };
  return (
    <li className="plan-item">
      <div className={submissionStyles.row}>
        <div className={styles.item}>
          <span className={styles.position} aria-label={'Position ' + item.position}>{item.position}</span>
          <div>
            <h3>{item.headline}</h3>
            <p className="muted">
              /{item.slug}
              {item.prioritized && <> · Goes first</>}
              {writing && <> · Being written</>}
            </p>
            {item.source && <StoryLine source={item.source} />}
            {item.brief && <p className={submissionStyles.body}>{item.brief}</p>}
          </div>
        </div>
        {!writing && (
          <div className="actions">
            <button disabled={pending} onClick={() => change.mutate({ prioritized: !item.prioritized })}>
              {item.prioritized ? 'Write in turn' : 'Write it first'}
            </button>
            <button className="text-button" aria-expanded={adding} onClick={toggleArticle}>
              {adding ? 'Close' : 'Add article'}
            </button>
            <button className="text-button" aria-expanded={editing} onClick={toggleEdit}>
              {editing ? 'Close' : 'Edit'}
            </button>
            <button className="text-button" disabled={pending} onClick={() => decline.mutate()}>Remove</button>
          </div>
        )}
      </div>
      <WritingStatus item={item} />
      <ErrorMessage error={change.error || decline.error} />
      {adding && (
        <>
          <WriteWithPinler project={project} item={item} base={base} onStarted={() => setAdding(false)} />
          <NewArticle project={project} item={item} onDone={() => setAdding(false)} />
        </>
      )}
      {editing && (
        <form className={submissionStyles.draft} onSubmit={event => {
          event.preventDefault();
          const form = new FormData(event.currentTarget);
          const value = (name: string) => String(form.get(name) ?? '').trim();
          change.mutate({ headline: value('headline'), slug: value('slug'), brief: value('brief') || null });
        }}>
          <label>Headline<input name="headline" required maxLength={160} defaultValue={item.headline} /></label>
          <label>Slug<input name="slug" required maxLength={100} pattern="[a-z0-9]+(-[a-z0-9]+)*" defaultValue={item.slug} /></label>
          <label>Brief for the writer <span className="optional">Optional</span>
            <textarea name="brief" rows={3} maxLength={5000} defaultValue={item.brief ?? ''}
              placeholder="Points to make, sources to use, the reader's question." />
          </label>
          <div className="actions"><button className="primary" disabled={pending}>Save headline</button></div>
        </form>
      )}
    </li>
  );
}
