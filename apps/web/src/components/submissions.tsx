'use client';
import { useEffect, useRef, useState, type ReactNode } from 'react';
import Link from 'next/link';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ApiError, collectPages, research } from '../lib/client';
import { downloadFile, submissionReportCsv } from '../lib/export';
import { displayTime, isActive, safeUrl, type Project, type Provider, type Run } from '../lib/models';
import {
  addressLabel, awaitsListingPage, canBeSent, canWriteSummary, catalogGuide, checkableStates, citedTimes,
  combineEstimates, displayDate, editableStates, fileLocation, followsThread, goalOf, hasReading, indexNote,
  latestCheck, latestIndexing, latestLink, latestSearch, linkedFromLabel, linkNote, measuredCapabilities, measuredFor,
  measuringProvider, ownSiteNotes, pinlerSends, pricingModels, productKinds, rankingGoals, receiptLabel,
  replaceableStates, rewriteLabels, rewritePlaceholder, routeLabel, rulesLink, searchNote, sentAt, siteFacts,
  stateLabel, withdrawableStates, writtenSummaryNote, type DestinationCandidate, type Handoff, type LinkedList,
  type Pricing, type ProductKind, type Receipt, type ProductProfile, type Recommendation, type Submission,
  type SubmissionDetail, type SubmissionReportLine, type SubmissionSummary, type RankingGoal, type SiteMetrics,
  type OwnSiteFigures, type SummarySuggestion,
  campaignPaces, dueNote, followedStates, nextSteps, paceOf, paceSummary, targetStatus, type CampaignSettings,
  type CampaignTarget, type SubmissionCampaign,
} from '../lib/submissions';
import type { Writer } from '../lib/content';
import { useWriters } from './content-writing';
import { useGitHubConnection } from './github-account';
import { EstimateNotice, useProviders, type RunEstimate } from './research';
import { ListingBadgePanel } from './listing-badge';
import { ShareReport } from './submission-share';
import { Empty, ErrorMessage, Source, Status } from './shared';
import styles from './submissions.module.css';

type Props = { project: Project };

export async function readProfile(path: string, signal: AbortSignal) {
  try {
    return await research<ProductProfile>(path, 'GET', undefined, undefined, signal);
  } catch (error) {
    if (error instanceof ApiError && error.status === 404) return null;
    throw error;
  }
}

function useProductProfile(project: Project) {
  return useQuery({
    queryKey: ['product-profile', project.id],
    queryFn: ({ signal }) => readProfile('projects/' + project.id + '/profile', signal)
  });
}

export function Submissions({ project }: Props) {
  const [selected, select] = useState<string | null>(null);
  const profile = useProductProfile(project);
  return (
    <div className="stack">
      <ProfilePanel project={project} profile={profile.data ?? null} loading={profile.isPending} error={profile.error} />
      {profile.data && <SummaryBand project={project} />}
      {profile.data && <Campaign project={project} onOpen={select} />}
      {profile.data && <Recommendations project={project} onOpen={select} />}
      {profile.data && <CitedSites project={project} />}
      {profile.data && <LinkedLists project={project} />}
      {profile.data && <Tracker project={project} selected={selected} onSelect={select} />}
    </div>
  );
}

function ProfilePanel({ project, profile, loading, error }: Props & {
  profile: ProductProfile | null; loading: boolean; error: unknown;
}) {
  const client = useQueryClient();
  const path = 'projects/' + project.id + '/profile';
  const [editing, setEditing] = useState(false);
  const refresh = () => client.invalidateQueries({ queryKey: ['destination-recommendations', project.id] });
  const save = useMutation({
    mutationFn: (body: Record<string, unknown>) => research<ProductProfile>(path, 'PUT', body),
    onSuccess: saved => {
      client.setQueryData(['product-profile', project.id], saved);
      setEditing(false);
      void refresh();
    }
  });
  const facts = useMutation({
    mutationFn: () => research<ProductProfile>(path + '/facts', 'POST', {}),
    onSuccess: saved => {
      client.setQueryData(['product-profile', project.id], saved);
      void refresh();
    }
  });
  const open = editing || (!loading && !profile && !error);
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>Product profile</h2>
        {profile && !open && <button className="text-button" onClick={() => setEditing(true)}>Edit profile</button>}
      </div>
      <ErrorMessage error={error || facts.error} />
      {loading && <p role="status">Loading product profile…</p>}
      {!profile && open && (
        <p className={styles.intro}>
          Describe the product once. Every entry Pinler prepares for a list or directory is built from this profile.
        </p>
      )}
      {open && <ProfileForm profile={profile} pending={save.isPending} error={save.error}
        onCancel={profile ? () => setEditing(false) : undefined} onSave={body => save.mutate(body)} />}
      {profile && !open && (
        <div className={styles.profile}>
          <div>
            <h3>{profile.name}</h3>
            <p>{profile.summary}</p>
            <p className="muted">
              {productKinds.find(([id]) => id === profile.kind)?.[1]} · Revision {profile.revision}
              {profile.categories.length > 0 && <> · {profile.categories.join(', ')}</>}
            </p>
            <div className={styles.links}>
              <Source raw={profile.websiteUrl ?? undefined} />
              <Source raw={profile.repositoryUrl ?? undefined} />
            </div>
          </div>
          {profile.repositoryUrl && (
            <div className={styles.facts}>
              {profile.facts ? (
                <dl className="metadata">
                  <div><dt>Stars</dt><dd>{profile.facts.stars ?? 'Unknown'}</dd></div>
                  <div><dt>Licence</dt><dd>{profile.facts.license ?? 'None found'}</dd></div>
                  <div><dt>Releases</dt><dd>{profile.facts.releaseCount ?? 'Unknown'}</dd></div>
                  <div><dt>Created</dt><dd>{displayDate(profile.facts.createdAt)}</dd></div>
                </dl>
              ) : (
                <p className="muted">Read the repository so Pinler can check each list&apos;s star, age and licence rules.</p>
              )}
              <div className="actions">
                <button disabled={facts.isPending} onClick={() => facts.mutate()}>
                  {facts.isPending ? 'Reading GitHub…' : profile.facts ? 'Read GitHub again' : 'Read GitHub facts'}
                </button>
                {profile.factsReadAt && <small>Read {displayTime(profile.factsReadAt)}</small>}
              </div>
            </div>
          )}
        </div>
      )}
    </section>
  );
}

function ProfileForm({ profile, pending, error, onSave, onCancel }: {
  profile: ProductProfile | null; pending: boolean; error: unknown;
  onSave: (body: Record<string, unknown>) => void; onCancel?: () => void;
}) {
  return (
    <form onSubmit={event => {
      event.preventDefault();
      const form = new FormData(event.currentTarget);
      const value = (name: string) => String(form.get(name) ?? '').trim();
      const optional = (name: string) => value(name) || null;
      const pricing = value('pricing') as Pricing;
      onSave({
        name: value('name'), kind: value('kind') as ProductKind, summary: value('summary'), description: value('description'),
        websiteUrl: optional('websiteUrl'), repositoryUrl: optional('repositoryUrl'), license: optional('license'), pricing,
        openSource: form.get('openSource') === 'on',
        categories: value('categories').split(',').map(item => item.trim()).filter(Boolean).slice(0, 12),
      });
    }}>
      <div className="form-row">
        <label>Product name<input name="name" required maxLength={160} defaultValue={profile?.name} /></label>
        <label>Kind
          <select name="kind" defaultValue={profile?.kind ?? 'mcp-server'}>
            {productKinds.map(([id, label]) => <option key={id} value={id}>{label}</option>)}
          </select>
        </label>
        <label>Pricing
          <select name="pricing" defaultValue={profile?.pricing ?? 'open-source'}>
            {pricingModels.map(([id, label]) => <option key={id} value={id}>{label}</option>)}
          </select>
        </label>
      </div>
      <label>One-line summary
        <input name="summary" required maxLength={500} defaultValue={profile?.summary}
          placeholder="Query PostgreSQL databases from any MCP client." />
      </label>
      <label>Description<textarea name="description" required maxLength={2000} rows={4} defaultValue={profile?.description} /></label>
      <div className="form-row">
        <label>Website <span className="optional">Optional</span>
          <input name="websiteUrl" type="url" pattern="https://.*" defaultValue={profile?.websiteUrl ?? ''} placeholder="https://" />
        </label>
        <label>GitHub repository <span className="optional">Optional</span>
          <input name="repositoryUrl" type="url" pattern="https://github\.com/[^/]+/[^/]+/?"
            defaultValue={profile?.repositoryUrl ?? ''} placeholder="https://github.com/owner/name" />
        </label>
      </div>
      <div className="form-row">
        <label>Licence <span className="optional">Optional</span>
          <input name="license" maxLength={80} defaultValue={profile?.license ?? ''} placeholder="MIT" />
        </label>
        <label>Categories <span className="optional">Comma separated</span>
          <input name="categories" defaultValue={profile?.categories.join(', ') ?? ''} placeholder="databases, search" />
        </label>
      </div>
      <label className="check"><input name="openSource" type="checkbox" defaultChecked={profile?.openSource ?? true} />
        The source code is public</label>
      <ErrorMessage error={error} />
      <div className="actions">
        <button className="primary" disabled={pending}>{pending ? 'Saving…' : 'Save profile'}</button>
        {onCancel && <button type="button" className="text-button" onClick={onCancel}>Cancel</button>}
      </div>
    </form>
  );
}

function SummaryBand({ project }: Props) {
  const summary = useQuery({
    queryKey: ['submission-summary', project.id],
    queryFn: ({ signal }) => research<SubmissionSummary>('projects/' + project.id + '/submissions/summary', 'GET',
      undefined, undefined, signal)
  });
  if (!summary.data) return <ErrorMessage error={summary.error} />;
  const counts = [['Prepared', summary.data.prepared], ['Needs you', summary.data.needsYou], ['Sent', summary.data.sent],
    ['Accepted', summary.data.accepted], ['Listed', summary.data.listed]] as const;
  return (
    <div>
      <dl className={styles.band} aria-label="Submission progress">
        {counts.map(([label, count]) => <div key={label}><dt>{label}</dt><dd>{count}</dd></div>)}
      </dl>
      {summary.data.ownSite && <OwnSite project={project} figures={summary.data.ownSite} />}
    </div>
  );
}

function OwnSite({ project, figures }: Props & { figures: OwnSiteFigures }) {
  const measurer = measuringProvider(useProviders().data);
  const measured = hasReading(figures.latest);
  if (!measured && !measurer) return null;
  return (
    <div className={styles.metrics} aria-label="Product site">
      {ownSiteNotes(figures).map(note => <p key={note} className="muted">{note}</p>)}
      {measurer && <MeasureSite project={project} site={figures.site} provider={measurer} measured={measured} />}
    </div>
  );
}

function runningCampaign(data: SubmissionCampaign | undefined) {
  if (!data?.campaign || !data.pace) return null;
  const { goal, size, paceCount, pacePer, paused } = data.campaign;
  return { data, settings: { goal, size, paceCount, pacePer, paused }, pace: data.pace };
}

function approvable(target: CampaignTarget) {
  return target.state !== 'approved' && target.destination !== null;
}

function Campaign({ project, onOpen }: Props & { onOpen: (id: string) => void }) {
  const client = useQueryClient();
  const [editing, setEditing] = useState(false);
  const [showAll, setShowAll] = useState(false);
  const path = 'projects/' + project.id + '/submission-campaign';
  const key = ['submission-campaign', project.id];
  const view = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => research<SubmissionCampaign>(path, 'GET', undefined, undefined, signal)
  });
  const show = (data: SubmissionCampaign) => client.setQueryData(key, data);
  const save = useMutation({
    mutationFn: (body: CampaignSettings) => research<SubmissionCampaign>(path, 'PUT', body),
    onSuccess: data => {
      show(data);
      setEditing(false);
    }
  });
  const decide = useMutation({
    mutationFn: (body: { destinationId: string; decision: 'approve' | 'drop' }) =>
      research<SubmissionCampaign>(path + '/targets', 'POST', body),
    onSuccess: show
  });
  const approveAll = useMutation({
    mutationFn: () => research<SubmissionCampaign>(path + '/approve-all', 'POST', {}),
    onSuccess: show
  });
  const prepare = usePrepareEntry(project, onOpen);
  const running = runningCampaign(view.data);
  const settings = running?.settings ?? null;
  const loaded = view.data !== undefined;
  const offerPlan = loaded && !running && !editing;
  const allTargets = running?.data.targets ?? [];
  const proposed = allTargets.filter(target => target.state === 'proposed').length;
  const approved = allTargets.filter(target => target.state === 'approved').length;
  let targets = allTargets;
  if (!showAll) targets = allTargets.slice(0, 8);
  let toggleLabel = 'Show all ' + allTargets.length;
  if (showAll) toggleLabel = 'Show the first 8';
  let pauseLabel = 'Pause';
  if (settings?.paused) pauseLabel = 'Resume';
  const busy = decide.isPending || approveAll.isPending;
  const note = running && dueNote(running.data);
  const goalLabel = rankingGoals.find(([value]) => value === settings?.goal)?.[1];
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>Campaign</h2>
        {settings && <span className="counter">{approved} of {settings.size} targets approved</span>}
      </div>
      <ErrorMessage error={view.error || save.error || decide.error || approveAll.error || prepare.error} />
      {view.isPending && <p role="status">Reading the campaign…</p>}
      {offerPlan && (
        <>
          <p className={styles.intro}>
            A campaign picks the destinations to aim at from the ranking and how many entries go out each day or week.
            You approve the targets, then each entry, before anything is sent.
          </p>
          <button className="primary" onClick={() => setEditing(true)}>Plan a campaign</button>
        </>
      )}
      {editing && (
        <CampaignForm settings={settings} pending={save.isPending} onSave={body => save.mutate(body)}
          onCancel={() => setEditing(false)} />
      )}
      {running && !editing && (
        <>
          <div className={styles.row + ' ' + styles.settings}>
            <p className="muted">Ranked by {goalLabel?.toLowerCase()}. {paceSummary(running.pace)}</p>
            <div className="actions">
              <button onClick={() => setEditing(true)}>Edit</button>
              <button disabled={save.isPending} onClick={() => save.mutate({ ...running.settings, paused: !running.settings.paused })}>
                {pauseLabel}
              </button>
            </div>
          </div>
          <div className={styles.listHead}>
            <h3>Due now</h3>
          </div>
          {note && <p className="muted">{note}</p>}
          <ul className={styles.targets}>
            {running.data.due.map(target => (
              <li key={target.destinationId} className={styles.row}>
                <div>
                  <strong>{target.destination?.name}</strong>
                  <p className="muted">{target.next && nextSteps[target.next]}</p>
                </div>
                <DueAction target={target} preparing={prepare.isPending && prepare.variables === target.destinationId}
                  disabled={prepare.isPending} onPrepare={() => prepare.mutate(target.destinationId)} onOpen={onOpen} />
              </li>
            ))}
          </ul>
          <div className={styles.listHead}>
            <h3>Targets</h3>
            {proposed > 0 && (
              <button disabled={busy} onClick={() => approveAll.mutate()}>Approve all {proposed} proposed</button>
            )}
          </div>
          {allTargets.length === 0 && (
            <p className="muted">No destination is left to propose. Raise the number of targets or change the product profile.</p>
          )}
          <ul className={styles.targets}>
            {targets.map(target => (
              <li key={target.destinationId} className={styles.row}>
                <div>
                  <strong>{target.destination?.name ?? target.destinationId}</strong>
                  <p className="muted">{targetStatus(target)}</p>
                </div>
                <div className="actions">
                  {approvable(target) && (
                    <button disabled={busy} onClick={() => decide.mutate({ destinationId: target.destinationId, decision: 'approve' })}>
                      Approve
                    </button>
                  )}
                  {target.state !== 'dropped' && (
                    <button className="text-button" disabled={busy}
                      onClick={() => decide.mutate({ destinationId: target.destinationId, decision: 'drop' })}>
                      Drop
                    </button>
                  )}
                </div>
              </li>
            ))}
          </ul>
          {allTargets.length > 8 && (
            <button className="text-button" onClick={() => setShowAll(value => !value)}>{toggleLabel}</button>
          )}
        </>
      )}
    </section>
  );
}

function DueAction({ target, preparing, disabled, onPrepare, onOpen }: {
  target: CampaignTarget; preparing: boolean; disabled: boolean; onPrepare: () => void; onOpen: (id: string) => void;
}) {
  const submission = target.submission;
  const opens = target.next !== 'prepare' && submission;
  if (opens) return <button onClick={() => onOpen(submission.id)}>Open entry</button>;
  let label = 'Prepare entry';
  if (preparing) label = 'Preparing…';
  return <button disabled={disabled} onClick={onPrepare}>{label}</button>;
}

function CampaignForm({ settings, pending, onSave, onCancel }: {
  settings: CampaignSettings | null; pending: boolean; onSave: (body: CampaignSettings) => void; onCancel: () => void;
}) {
  let saveLabel = 'Propose targets';
  if (settings) saveLabel = 'Save campaign';
  if (pending) saveLabel = 'Saving…';
  return (
    <form onSubmit={event => {
      event.preventDefault();
      const form = new FormData(event.currentTarget);
      const value = (name: string) => String(form.get(name) ?? '');
      onSave({ goal: goalOf(value('goal')), size: Number(value('size')), paceCount: Number(value('paceCount')),
        pacePer: paceOf(value('pacePer')), paused: settings?.paused ?? false });
    }}>
      <div className="form-row">
        <label>Rank by
          <select name="goal" defaultValue={settings?.goal ?? 'fit'}>
            {rankingGoals.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
          </select>
        </label>
        <label>Destinations to aim at
          <input name="size" type="number" required min={1} max={200} defaultValue={settings?.size ?? 25} />
        </label>
      </div>
      <div className="form-row">
        <label>Entries, at most
          <input name="paceCount" type="number" required min={1} max={100} defaultValue={settings?.paceCount ?? 3} />
        </label>
        <label>Every
          <select name="pacePer" defaultValue={settings?.pacePer ?? 'day'}>
            {campaignPaces.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
          </select>
        </label>
      </div>
      <p className="muted">Saving proposes destinations from the top of the ranking. Targets you approved or dropped stay as they are.</p>
      <div className="actions">
        <button className="primary" disabled={pending}>{saveLabel}</button>
        <button type="button" className="text-button" onClick={onCancel}>Cancel</button>
      </div>
    </form>
  );
}

function usePrepareEntry(project: Project, onOpen: (id: string) => void) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (destinationId: string) => research<Submission>('projects/' + project.id + '/submissions', 'POST',
      { destinationId }, crypto.randomUUID()),
    onSuccess: async submission => {
      await Promise.all(['submissions', 'submission-summary', 'destination-recommendations', 'submission-replacements',
        'linked-lists', 'submission-campaign']
        .map(key => client.invalidateQueries({ queryKey: [key, project.id] })));
      onOpen(submission.id);
    }
  });
}

function Recommendations({ project, onOpen }: Props & { onOpen: (id: string) => void }) {
  const [showAll, setShowAll] = useState(false);
  const [goal, setGoal] = useState<RankingGoal>('fit');
  const measurer = measuringProvider(useProviders().data);
  const list = useQuery({
    queryKey: ['destination-recommendations', project.id, goal],
    queryFn: ({ signal }) => research<Recommendation[]>('projects/' + project.id + '/destination-recommendations?limit=60&goal=' + goal,
      'GET', undefined, undefined, signal)
  });
  const figureGoal = goal !== 'fit';
  const listed = Boolean(list.data?.length);
  const anyMeasured = list.data?.some(item => measuredFor(goal, item.siteMetrics)) ?? false;
  const noneMeasured = figureGoal && listed && !anyMeasured;
  const prepare = usePrepareEntry(project, onOpen);
  const items = showAll ? list.data : list.data?.slice(0, 8);
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>Where to list it</h2>
        {list.data && <span className="counter">{list.data.length} destinations fit this product</span>}
      </div>
      <label className={styles.goal}>
        Rank by
        <select value={goal} onChange={event => setGoal(goalOf(event.target.value))}>
          {rankingGoals.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
        </select>
      </label>
      {noneMeasured && (
        <p className="muted">No destination here has this figure yet, so the list keeps its fit order. Measure a site to rank it first.</p>
      )}
      <ErrorMessage error={list.error || prepare.error} />
      {list.isPending && <p role="status">Ranking destinations…</p>}
      {list.data?.length === 0 && (
        <Empty title="No destination takes this kind of product yet">
          <p>Change the product kind, or add a destination to the catalog.</p>
        </Empty>
      )}
      <div>
        {items?.map(item => (
          <DestinationRow key={item.destination.id} item={item} prepare={prepare} onOpen={onOpen}>
            {item.siteMetrics && <SiteFigures project={project} metrics={item.siteMetrics} measurer={measurer} />}
          </DestinationRow>
        ))}
      </div>
      {list.data && list.data.length > 8 && (
        <button className="text-button" onClick={() => setShowAll(value => !value)}>
          {showAll ? 'Show the top 8' : 'Show all ' + list.data.length}
        </button>
      )}
    </section>
  );
}

// Without a reading or a provider that can take one, the card stays as it was.
function SiteFigures({ project, metrics, measurer }: Props & { metrics: SiteMetrics; measurer: Provider | null }) {
  const measured = hasReading(metrics);
  if (!measured && !measurer) return null;
  return (
    <div className={styles.metrics}>
      <p className="muted">{siteFacts(metrics)}</p>
      {measurer && <MeasureSite project={project} site={metrics.site} provider={measurer} measured={measured} />}
    </div>
  );
}

// Both runs are metered, so the person reads what they reserve before either one starts.
function MeasureSite({ project, site, provider, measured }: Props & { site: string; provider: Provider; measured: boolean }) {
  const client = useQueryClient();
  const base = 'projects/' + project.id;
  const [started, setStarted] = useState<string[]>([]);
  const refreshFigures = () => Promise.all(['destination-recommendations', 'submission-summary']
    .map(key => client.invalidateQueries({ queryKey: [key, project.id] })));
  const payloads = measuredCapabilities.map(capability => ({ providerId: provider.id, capability, input: { target: site } }));
  const estimate = useMutation({
    mutationFn: () => Promise.all(payloads.map(payload => research<RunEstimate>(base + '/estimates', 'POST', payload)))
  });
  const start = useMutation({
    mutationFn: () => Promise.all(payloads.map(payload => research<Run>(base + '/runs', 'POST', payload, crypto.randomUUID()))),
    onSuccess: runs => {
      setStarted(runs.map(run => run.id));
      estimate.reset();
    }
  });
  const progress = useQuery({
    queryKey: ['site-measurement', project.id, ...started],
    enabled: started.length > 0,
    queryFn: async ({ signal }) => {
      const runs = await Promise.all(started.map(id => research<Run>(base + '/runs/' + id, 'GET', undefined, undefined, signal)));
      const finished = !runs.some(run => isActive(run.status));
      if (finished) await refreshFigures();
      return runs;
    },
    refetchInterval: query => {
      const runs = query.state.data;
      const finished = runs && !runs.some(run => isActive(run.status));
      if (finished) return false;
      return 3000;
    }
  });
  const runs = progress.data;
  const waiting = !runs || runs.some(run => isActive(run.status));
  const measuring = started.length > 0 && waiting;
  const failed = runs?.filter(run => run.status === 'failed') ?? [];
  let measureLabel = 'Measure';
  if (measured) measureLabel = 'Measure again';
  if (estimate.isPending) measureLabel = 'Estimating…';
  let startLabel = 'Start both runs';
  if (start.isPending) startLabel = 'Starting…';
  return (
    <>
      <ErrorMessage error={estimate.error || start.error || progress.error} />
      {failed.map(run => <p key={run.id} className={styles.unmet}>The {run.capability} run failed: {run.error ?? 'no reason given'}.</p>)}
      {measuring && <p role="status" className="muted">Measuring {site}. The figures appear here when both runs finish.</p>}
      {estimate.data && (
        <>
          <p className="muted">Measuring starts two metered runs with {provider.name}: a backlinks summary and a domain overview.</p>
          <EstimateNotice estimate={combineEstimates(estimate.data)} />
          <div className="actions">
            <button className="primary" disabled={start.isPending} onClick={() => start.mutate()}>{startLabel}</button>
            <button disabled={start.isPending} onClick={() => estimate.reset()}>Cancel</button>
          </div>
        </>
      )}
      {!estimate.data && !measuring && (
        <button className="text-button" disabled={estimate.isPending} onClick={() => estimate.mutate()}>{measureLabel}</button>
      )}
    </>
  );
}

// Shown only when there is something to review: the person decides which of these sites take listings.
function CitedSites({ project }: Props) {
  const list = useQuery({
    queryKey: ['destination-candidates', project.id],
    queryFn: ({ signal }) => research<DestinationCandidate[]>('projects/' + project.id + '/destination-candidates?limit=8',
      'GET', undefined, undefined, signal)
  });
  if (list.error) return <ErrorMessage error={list.error} />;
  if (!list.data?.length) return null;
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>Cited sites without a playbook</h2>
      </div>
      <p className="muted">
        AI answers in this project cited these sites in the last 90 days, and the catalog has no playbook for them yet. If one
        takes listings, propose it for the catalog.
      </p>
      <ul className={styles.reasons}>
        {list.data.map(item => <li key={item.site}>{item.site}, {citedTimes(item.citations)}</li>)}
      </ul>
      <p className={styles.proposal}><a className="text-link" href={catalogGuide} target="_blank" rel="noopener noreferrer">Propose a destination</a></p>
    </section>
  );
}

// Shown only when there is something to review: lists that the lists this project prepared entries for link to.
function LinkedLists({ project }: Props) {
  const list = useQuery({
    queryKey: ['linked-lists', project.id],
    queryFn: ({ signal }) => research<LinkedList[]>('projects/' + project.id + '/destination-candidates/lists?limit=8',
      'GET', undefined, undefined, signal)
  });
  if (list.error) return <ErrorMessage error={list.error} />;
  if (!list.data?.length) return null;
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>Lists your lists link to</h2>
      </div>
      <p className="muted">
        The lists you prepared entries for link to these lists, and the catalog has no playbook for them yet. If one takes
        entries like yours, propose it for the catalog.
      </p>
      <ul className={styles.reasons}>
        {list.data.map(item => (
          <li key={item.repository}>
            <a className="text-link" href={item.url} target="_blank" rel="noopener noreferrer">{item.repository}</a>,{' '}
            {linkedFromLabel(item.linkedFrom)}
          </li>
        ))}
      </ul>
      <p className={styles.proposal}><a className="text-link" href={catalogGuide} target="_blank" rel="noopener noreferrer">Propose a destination</a></p>
    </section>
  );
}

function DestinationRow({ item, prepare, onOpen, heading = 'h3', children }: {
  item: Recommendation;
  prepare: ReturnType<typeof usePrepareEntry>;
  onOpen: (id: string) => void;
  heading?: 'h3' | 'h5';
  children?: ReactNode;
}) {
  const Heading = heading;
  const preparing = prepare.isPending && prepare.variables === item.destination.id;
  return (
    <article className="plan-item">
      <div className={styles.row}>
        <div>
          <Heading>{item.destination.name}</Heading>
          <p className="muted">{routeLabel(item.destination)}</p>
        </div>
        {item.submission ? (
          <button onClick={() => onOpen(item.submission!.id)}>
            Open {stateLabel(item.submission.state)}
          </button>
        ) : (
          <button disabled={prepare.isPending} onClick={() => prepare.mutate(item.destination.id)}>
            {preparing ? 'Preparing…' : 'Prepare entry'}
          </button>
        )}
      </div>
      <ul className={styles.reasons}>
        {item.reasons.map(reason => <li key={reason}>{reason}</li>)}
        {item.eligibility.unmet.map(rule => (
          <li key={rule.reason} className={styles.unmet}>
            {rule.reason}{rule.qualifiesOn && <> Qualifies from {rule.qualifiesOn}.</>}
          </li>
        ))}
      </ul>
      {children}
    </article>
  );
}

function Replacements({ project, submissionId, onOpen }: Props & { submissionId: string; onOpen: (id: string) => void }) {
  const list = useQuery({
    queryKey: ['submission-replacements', project.id, submissionId],
    queryFn: ({ signal }) => research<Recommendation[]>('projects/' + project.id + '/submissions/' + submissionId + '/replacements',
      'GET', undefined, undefined, signal)
  });
  const prepare = usePrepareEntry(project, onOpen);
  return (
    <div className={styles.replacements}>
      <h4>Try instead</h4>
      <ErrorMessage error={list.error || prepare.error} />
      {list.isPending && <p role="status">Finding other destinations…</p>}
      {list.data?.length === 0 && <p className="muted">No other destination is ready for this product right now.</p>}
      {list.data?.map(item => (
        <DestinationRow key={item.destination.id} item={item} prepare={prepare} onOpen={onOpen} heading="h5" />
      ))}
    </div>
  );
}

function Tracker({ project, selected, onSelect }: Props & { selected: string | null; onSelect: (id: string | null) => void }) {
  const list = useQuery({
    queryKey: ['submissions', project.id],
    queryFn: ({ signal }) => collectPages<Submission>('projects/' + project.id + '/submissions', signal)
  });
  const report = useMutation({
    mutationFn: () => collectPages<SubmissionReportLine>('projects/' + project.id + '/submissions/report'),
    onSuccess: lines => {
      const csv = submissionReportCsv(lines);
      downloadFile('submissions-report-' + project.id + '.csv', csv, 'text/csv;charset=utf-8');
    }
  });
  const [panel, setPanel] = useState<'share' | 'badge' | null>(null);
  const sharing = panel === 'share';
  const showingBadge = panel === 'badge';
  function toggle(name: 'share' | 'badge') {
    if (panel === name) return setPanel(null);
    setPanel(name);
  }
  const hasEntries = Boolean(list.data?.length);
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>Submissions</h2>
        {hasEntries && (
          <div className={styles.titleActions}>
            <Link className="text-button" href={'/print/submissions/' + encodeURIComponent(project.id)}>Print report</Link>
            <button className="text-button" disabled={report.isPending} onClick={() => report.mutate()}>Download CSV</button>
            <button className="text-button" aria-expanded={sharing} onClick={() => toggle('share')}>
              Share report
            </button>
            <button className="text-button" aria-expanded={showingBadge} onClick={() => toggle('badge')}>
              Badge
            </button>
          </div>
        )}
      </div>
      {hasEntries && sharing && <ShareReport project={project} />}
      {hasEntries && showingBadge && <ListingBadgePanel project={project} />}
      <ErrorMessage error={list.error ?? report.error} />
      {list.isPending && <p role="status">Loading submissions…</p>}
      {list.data?.length === 0 && (
        <Empty title="Nothing prepared yet">
          <p>Choose a destination above. Pinler prepares the entry in its own format and sends nothing.</p>
        </Empty>
      )}
      {list.data?.map(item => (
        <article className="plan-item" key={item.id} id={'submission-' + item.id}>
          <div className={styles.row}>
            <div>
              <h3>{item.destination?.name ?? item.destinationId}</h3>
              <p className="muted">
                <Status status={stateLabel(item.state)} /> · Changed {displayTime(item.updatedAt)}
                {item.problems.length > 0 && <> · {item.problems.length} to fix</>}
              </p>
            </div>
            <button className="text-button" aria-expanded={selected === item.id}
              onClick={() => onSelect(selected === item.id ? null : item.id)}>
              {selected === item.id ? 'Close' : 'Review'}
            </button>
          </div>
          {selected === item.id && <Draft project={project} id={item.id} onOpen={onSelect} />}
        </article>
      ))}
    </section>
  );
}

function Draft({ project, id, onOpen }: Props & { id: string; onOpen: (id: string) => void }) {
  const client = useQueryClient();
  const profile = useProductProfile(project);
  const path = 'projects/' + project.id + '/submissions/' + id;
  const detail = useQuery({
    queryKey: ['submission', project.id, id],
    queryFn: ({ signal }) => research<SubmissionDetail>(path, 'GET', undefined, undefined, signal),
    refetchInterval: pollWhileSending
  });
  const settle = async () => {
    await Promise.all(['submissions', 'submission-summary', 'destination-recommendations', 'submission', 'submission-handoff',
      'linked-lists', 'submission-campaign']
      .map(key => client.invalidateQueries({ queryKey: [key, project.id] })));
  };
  const state = detail.data?.state;
  const previousState = useRef(state);
  useEffect(() => {
    const sendingEnded = previousState.current === 'sending' && state !== 'sending';
    previousState.current = state;
    if (sendingEnded) void settle();
  });
  const change = useMutation({
    mutationFn: (input: { action: 'refresh' | 'withdraw' | 'skip' } | { approve: string } | { section?: string | null; entry?: string | null }) => {
      if ('action' in input) return research<Submission>(path + '/' + input.action, 'POST', {});
      if ('approve' in input) return research<Submission>(path + '/approve', 'POST', { contentHash: input.approve });
      return research<Submission>(path, 'PATCH', input);
    },
    onSuccess: settle
  });
  const item = detail.data;
  if (!item) return detail.isPending ? <p role="status">Loading the prepared entry…</p> : <ErrorMessage error={detail.error} />;
  const editable = editableStates.includes(item.state);
  const readyDraft = item.state === 'draft' && item.problems.length === 0;
  const sendable = takesSubmissions(item);
  const approvable = readyDraft && sendable;
  const unsendable = readyDraft && !sendable;
  const withdrawable = withdrawableStates.includes(item.state) && !item.receipt;
  const actionable = editable || withdrawable;
  const prepared = item.change;
  const form = safeUrl(prepared.form?.url);
  let refreshLabel = 'Check the list again';
  if (prepared.registry) {
    refreshLabel = 'Check the registry again';
  }
  return (
    <div className={styles.draft}>
      <ErrorMessage error={change.error} />
      {item.error && !item.receipt && <p className="notice" role="status">{item.error}</p>}
      {item.problems.length > 0 && (
        <div className="notice error" role="alert">
          <ul className={styles.problems}>{item.problems.map(problem => <li key={problem.message}>{problem.message}</li>)}</ul>
        </div>
      )}
      {editable && <SearchLine item={item} />}
      {editable && item.sections.length > 0 && (
        <label>Section of the list
          <select value={item.section ?? ''} disabled={change.isPending}
            onChange={event => change.mutate({ section: event.target.value || null })}>
            <option value="">Choose a section</option>
            {item.sections.map(section => <option key={section} value={section}>{section}</option>)}
          </select>
        </label>
      )}
      {prepared.file && (
        <div>
          <p className="muted">{fileLocation(prepared)}</p>
          {prepared.entry && !prepared.registry && (
            <pre className={styles.diff}>
              {prepared.before && <span>{'  ' + prepared.before + '\n'}</span>}
              <ins>{'+ ' + prepared.entry + '\n'}</ins>
              {prepared.after && <span>{'  ' + prepared.after}</span>}
            </pre>
          )}
          {prepared.content && <pre>{prepared.content}</pre>}
        </div>
      )}
      {editable && (
        <Rewrite project={project} item={item} placeholder={rewritePlaceholder(prepared, profile.data?.summary ?? '')}
          pending={change.isPending}
          onSave={entry => change.mutate({ entry })} />
      )}
      {prepared.pullRequest && (
        <div>
          <h4>Pull request</h4>
          <p><strong>{prepared.pullRequest.title}</strong></p>
          <p className={styles.body}>{prepared.pullRequest.body}</p>
        </div>
      )}
      {prepared.issue && (
        <div>
          <h4>Issue on {prepared.issue.repository}</h4>
          <p><strong>{prepared.issue.title}</strong></p>
          <p className={styles.body}>{prepared.issue.body}</p>
        </div>
      )}
      {form && prepared.summary && (
        <div>
          <h4>Summary for the form</h4>
          <p className={styles.body}>{prepared.summary}</p>
        </div>
      )}
      {form && <p><a className="text-link" href={form} target="_blank" rel="noopener noreferrer">Open the submission form</a></p>}
      {prepared.checklist.length > 0 && (
        <div>
          <h4>{checklistTitle(item.state)}</h4>
          <ul className={styles.checklist}>{prepared.checklist.map(line => <Check key={line} line={line} />)}</ul>
        </div>
      )}
      <Send project={project} item={item} onChanged={settle} />
      {replaceableStates.includes(item.state) && <Replacements project={project} submissionId={item.id} onOpen={onOpen} />}
      {approvable && (
        <p className="muted">Approving records this exact version. A later change to the entry or to the list needs a new approval.</p>
      )}
      {unsendable && (
        <p className="muted">Pinler cannot send an entry to {item.destination?.name ?? 'this destination'} yet. Skip it for now.</p>
      )}
      {actionable && (
        <div className="actions">
          {approvable && (
            <button className="primary" disabled={change.isPending} onClick={() => change.mutate({ approve: item.contentHash })}>
              Approve this entry
            </button>
          )}
          {editable && (
            <button disabled={change.isPending} onClick={() => change.mutate({ action: 'refresh' })}>
              {refreshLabel}
            </button>
          )}
          {item.state === 'draft' && (
            <button className="text-button" disabled={change.isPending} onClick={() => change.mutate({ action: 'skip' })}>
              Skip this destination
            </button>
          )}
          {withdrawable && (
            <button className="text-button" disabled={change.isPending} onClick={() => change.mutate({ action: 'withdraw' })}>
              Withdraw
            </button>
          )}
        </div>
      )}
    </div>
  );
}

function Send({ project, item, onChanged }: Props & { item: SubmissionDetail; onChanged: () => Promise<void> }) {
  const path = 'projects/' + project.id + '/submissions/' + item.id;
  const ready = item.state === 'approved';
  const handoff = useQuery({
    queryKey: ['submission-handoff', project.id, item.id, item.contentHash],
    queryFn: ({ signal }) => research<Handoff>(path + '/handoff', 'GET', undefined, undefined, signal),
    enabled: ready
  });
  const method = item.destination?.method ?? 'none';
  if (item.receipt) return <Followed project={project} item={item} receipt={item.receipt} onChanged={onChanged} />;
  if (item.state === 'sending') {
    return (
      <p className={styles.sent} role="status">
        Sending. Pinler is opening the pull request with the connected GitHub account, and this page updates when it is open.
      </p>
    );
  }
  const uncertain = item.state === 'uncertain';
  if (!ready && !uncertain) return null;
  const byForm = method === 'web-form';
  const byRegistry = method === 'registry-api';
  const byGitHub = !byForm && !byRegistry;
  // The last step is the agent's call that records the address. The person records it with the form below.
  const publishSteps = handoff.data?.steps.slice(0, -1) ?? [];
  const manual = safeUrl(handoff.data?.manualLink ?? undefined);
  return (
    <div className={styles.send}>
      <h4>Send it</h4>
      {pinlerSends(item) && <SendFromAccount project={project} item={item} onChanged={onChanged} />}
      {uncertain && (
        <p className="muted">If you can see the pull request on GitHub already, record its address instead.</p>
      )}
      <ErrorMessage error={handoff.error} />
      {ready && byForm && (
        <p className="muted">
          Fill in the form from this entry, or ask your coding agent to fill it in your own browser. Then record the address of the
          listing or of the confirmation page. Pinler follows a listing page on the destination's own site and tells you when it
          shows your product.
        </p>
      )}
      {ready && byRegistry && (
        <>
          <p className="muted">
            Ask your coding agent to publish this server. It reads the steps with <code>get_submission_handoff</code>, publishes
            with mcp-publisher and the GitHub login on your machine, then records the registry address. Pinler never receives
            that login.
          </p>
          {publishSteps.length > 0 && (
            <details>
              <summary>Publish it yourself</summary>
              <ol className={styles.checklist}>{publishSteps.map(step => <li key={step}>{step}</li>)}</ol>
            </details>
          )}
        </>
      )}
      {ready && byGitHub && (
        <p className="muted">
          Ask your coding agent to send this entry. It reads it with <code>get_submission_handoff</code>, opens it with the GitHub
          login on your machine and records the address. Pinler never receives that login.
        </p>
      )}
      {!byForm && manual && (
        <p><a className="text-link" href={manual} target="_blank" rel="noopener noreferrer">Send it yourself on GitHub</a></p>
      )}
      <RecordAddress path={path} label={addressLabel(method)} onChanged={onChanged} />
    </div>
  );
}

function RecordAddress({ path, label, onChanged }: { path: string; label: string; onChanged: () => Promise<void> }) {
  const record = useMutation({
    mutationFn: (url: string) => research<Submission>(path + '/result', 'POST', { url, route: 'manual' }),
    onSuccess: onChanged
  });
  return (
    <>
      <form className={styles.record} onSubmit={event => {
        event.preventDefault();
        const url = String(new FormData(event.currentTarget).get('url') ?? '').trim();
        if (url) record.mutate(url);
      }}>
        <label>{label}
          <input name="url" type="url" pattern="https://.*" required maxLength={500} placeholder="https://" />
        </label>
        <button disabled={record.isPending}>Record it</button>
      </form>
      <ErrorMessage error={record.error} />
    </>
  );
}

// Only for a list that lets Pinler open the pull request, with the account a person connected under Workspace providers.
function SendFromAccount({ project, item, onChanged }: Props & { item: SubmissionDetail; onChanged: () => Promise<void> }) {
  const connection = useGitHubConnection();
  const send = useMutation({
    mutationFn: () => research<Submission>('projects/' + project.id + '/submissions/' + item.id + '/send', 'POST', {}),
    onSuccess: onChanged
  });
  const account = connection.data;
  if (!account) return <ErrorMessage error={connection.error} />;
  if (!account.connected) {
    return (
      <p className="muted">
        This list lets Pinler open the pull request for you.{' '}
        <Link className="text-link" href="/providers#provider-github">Connect a GitHub account</Link> to send it from here.
      </p>
    );
  }
  let label = 'Send from @' + account.login;
  if (item.state === 'uncertain') label = 'Try again from @' + account.login;
  return (
    <div className={styles.account}>
      <p className="muted">
        Pinler forks the list with @{account.login}, adds this exact entry on a branch of its own and opens the pull request. New
        entries go out slowly, so a list never gets a burst of them from one account.
      </p>
      <div className="actions">
        <button className="primary" disabled={send.isPending} onClick={() => send.mutate()}>{label}</button>
      </div>
      <ErrorMessage error={send.error} />
    </div>
  );
}

function pollWhileSending(query: { state: { data?: SubmissionDetail } }) {
  if (query.state.data?.state === 'sending') return 3000;
  return false;
}

function Followed({ project, item, receipt, onChanged }: Props & {
  item: SubmissionDetail;
  receipt: Receipt;
  onChanged: () => Promise<void>;
}) {
  const path = 'projects/' + project.id + '/submissions/' + item.id;
  const check = useMutation({
    mutationFn: () => research<Submission>(path + '/check', 'POST', {}),
    onSuccess: onChanged
  });
  const sentTo = safeUrl(receipt.url);
  const link = sentTo
    ? <a className="text-link" href={sentTo} target="_blank" rel="noopener noreferrer">{receiptLabel(receipt, item.change)}</a>
    : receiptLabel(receipt, item.change);
  const checkable = checkableStates(receipt).includes(item.state);
  return (
    <div className={styles.followed}>
      <p className={styles.sent}><FollowedStatus item={item} link={link} receipt={receipt} /></p>
      {item.state === 'listed' && <LinkLine item={item} />}
      {item.state === 'listed' && <IndexLine item={item} />}
      {item.error && <p className="muted">{item.error}</p>}
      {checkable && (
        <div className="actions">
          <button disabled={check.isPending} onClick={() => check.mutate()}>Check now</button>
          {item.lastCheckedAt && <span className="muted">Last checked {displayTime(item.lastCheckedAt)}</span>}
        </div>
      )}
      <ErrorMessage error={check.error} />
      {awaitsListingPage(item) && <RecordAddress path={path} label="Listing page address" onChanged={onChanged} />}
    </div>
  );
}

function FollowedStatus({ item, link, receipt }: { item: SubmissionDetail; link: ReactNode; receipt: Receipt }) {
  if (item.state === 'accepted') return <>Accepted: {link}.</>;
  if (item.state === 'declined') return <>Closed without being accepted: {link}. This destination can be prepared again.</>;
  if (item.state === 'needs_you') return <NeedsYou item={item} link={link} />;
  const registry = item.change.registry !== undefined;
  if (item.state === 'listed' && registry) {
    return <>Listed on the registry: {link}. Pinler checks it every few hours and tells you if it is removed.</>;
  }
  if (item.state === 'listed') {
    return <>Listed: {link}. Pinler checks the page every few hours and tells you if your product disappears from it.</>;
  }
  if (item.state === 'removed' && registry) {
    return <>The registry no longer lists this server: {link}. This destination can be prepared again.</>;
  }
  if (item.state === 'removed') {
    return <>The listing page no longer shows your product: {link}. This destination can be prepared again.</>;
  }
  const sent = item.state === 'sent';
  return (
    <>
      Sent {displayDate(sentAt(item))}: {link}.
      {sent && followUp(receipt, registry)}
    </>
  );
}

// What Pinler keeps watching once the entry is out.
function followUp(receipt: Receipt, registry: boolean) {
  if (receipt.kind === 'form') return ' Once the destination shows your product, record its listing page and Pinler follows it.';
  if (registry) return ' Pinler checks the registry every few hours and tells you when it lists the server.';
  if (receipt.kind === 'listing') return ' Pinler checks the page every few hours and tells you when it shows your product.';
  if (followsThread(receipt)) return ' Pinler checks it every few hours and tells you when it is merged, closed or answered.';
  return null;
}

// Whether the listing page links to the product, and whether search engines may follow that link.
function LinkLine({ item }: { item: SubmissionDetail }) {
  const recorded = latestLink(item.events);
  if (!recorded) return null;
  return <p className={styles.sent}>{linkNote(recorded.link)}</p>;
}

// Whether search engines may index the listing page.
function IndexLine({ item }: { item: SubmissionDetail }) {
  const note = indexNote(latestIndexing(item.events));
  if (!note) return null;
  return <p className={styles.sent}>{note}</p>;
}

// What the destination's own search showed when the entry was last prepared.
function SearchLine({ item }: { item: SubmissionDetail }) {
  const search = latestSearch(item.events);
  if (!search) return null;
  const note = searchNote(search.state, item.destination?.name ?? 'the destination');
  const address = safeUrl(search.url);
  if (!note && !address) return null;
  return (
    <p className="muted">
      {note}{note && ' '}
      {address && <a className="text-link" href={address} target="_blank" rel="noopener noreferrer">Open the search</a>}
    </p>
  );
}

function NeedsYou({ item, link }: { item: SubmissionDetail; link: ReactNode }) {
  const latest = latestCheck(item.events);
  const answer = safeUrl(latest?.url ?? undefined);
  if (latest?.reason === 'changes-requested') {
    return <>A maintainer asked for changes on {link}. Update it on GitHub, then check again.</>;
  }
  return (
    <>
      A maintainer wrote on {link}.{' '}
      {answer && <a className="text-link" href={answer} target="_blank" rel="noopener noreferrer">Read the comment</a>}
      {answer && '. '}Answer there, then check again.
    </>
  );
}

function checklistTitle(state: Submission['state']) {
  if (editableStates.includes(state)) return 'Before you send';
  return "The destination's checklist";
}

function takesSubmissions(item: Submission) {
  if (!item.destination) return false;
  if (item.destination.automation === 'closed') return false;
  if (item.destination.method === 'none') return false;
  return canBeSent(item.change);
}

type WrittenSummary = { suggestion: SummarySuggestion; writer: string };

function useSummaryWriter(project: Project, item: SubmissionDetail, onWritten: (written: WrittenSummary) => void) {
  const writers = useWriters();
  const [choice, setChoice] = useState('');
  const connected = writers.data?.filter(writer => writer.configured) ?? [];
  const writer = connected.find(entry => entry.id === choice) ?? connected[0];
  const write = useMutation({
    mutationFn: (chosen: Writer) => research<SummarySuggestion>(
      'projects/' + project.id + '/submissions/' + item.id + '/summary-suggestion', 'POST', { writerId: chosen.id }),
    onSuccess: (suggestion, chosen) => onWritten({ suggestion, writer: chosen.name })
  });
  return { writers, connected, writer, choose: setChoice, write };
}

function Rewrite({ project, item, placeholder, pending, onSave }: Props & {
  item: SubmissionDetail; placeholder: string; pending: boolean; onSave: (entry: string | null) => void;
}) {
  const labels = rewriteLabels(item.change);
  const [written, setWritten] = useState<WrittenSummary | null>(null);
  const model = useSummaryWriter(project, item, setWritten);
  const save = (entry: string | null) => {
    setWritten(null);
    onSave(entry);
  };
  const shown = written?.suggestion.entry ?? item.entryOverride ?? '';
  const allowed = canWriteSummary(item.destination);
  const writersRead = !model.writers.isPending;
  const noModel = writersRead && !model.writer;
  const askToConnect = allowed && noModel;
  const severalModels = model.connected.length > 1;
  const choosesModel = allowed && severalModels;
  let offered: Writer | undefined;
  if (allowed) offered = model.writer;
  let writeLabel = 'Write it with ' + (offered?.name ?? '');
  if (model.write.isPending) writeLabel = 'Writing…';
  return (
    <details>
      <summary>{labels.title}</summary>
      <form key={(item.entryOverride ?? '') + '|' + shown} onSubmit={event => {
        event.preventDefault();
        const entry = String(new FormData(event.currentTarget).get('entry') ?? '').trim();
        save(entry || null);
      }}>
        <textarea name="entry" rows={3} maxLength={1000} defaultValue={shown} placeholder={placeholder} />
        {written && <p className="muted">{writtenSummaryNote(written.writer, written.suggestion)}</p>}
        <div className="actions">
          <button disabled={pending}>{labels.save}</button>
          {choosesModel && (
            <select aria-label="Writing model" value={offered?.id} onChange={event => model.choose(event.currentTarget.value)}>
              {model.connected.map(entry => <option key={entry.id} value={entry.id}>{entry.name}</option>)}
            </select>
          )}
          {offered && (
            <button type="button" disabled={model.write.isPending} onClick={() => model.write.mutate(offered)}>
              {writeLabel}
            </button>
          )}
          {item.entryOverride && (
            <button type="button" className="text-button" onClick={() => save(null)}>{labels.reset}</button>
          )}
        </div>
      </form>
      {allowed && <ErrorMessage error={model.writers.error || model.write.error} />}
      {askToConnect && (
        <p className="muted">
          A writing model can draft it within this destination&apos;s limit: <Link className="text-link"
            href="/providers#writing-models">connect one</Link> with your own key.
        </p>
      )}
    </details>
  );
}

function Check({ line }: { line: string }) {
  const rules = safeUrl(rulesLink(line) ?? undefined);
  if (!rules) return <li>{line}</li>;
  return (
    <li>
      <a className="text-link" href={rules} target="_blank" rel="noopener noreferrer">
        Read the destination&apos;s rules
      </a>
    </li>
  );
}
