'use client';
import { useState, type FormEvent } from 'react';
import Link from 'next/link';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ApiError, research } from '../lib/client';
import { displayTime, type Project, type Provider } from '../lib/models';
import {
  confirmLabel, defaultTrackingInterval, linesOf, liveAnswerRoutes, mentionLimits, missesProduct, ownerLabels, pageRange,
  pageWindows, pausedLine, previewLine, readingLines, removalLine, routeFields, routeLine, scheduledRemovals, trackedLine,
  trackingIntervals,
  type BuyerQuestions, type CitedPage, type CitedPages, type PageOwner, type QuestionSuggestions, type SavedBuyerQuestions,
  type TrackingPreview,
} from '../lib/mentions';
import { Pitches } from './pitches';
import { Prospects } from './prospects';
import { EstimateNotice, ProviderFields, researchPayload, useProviders } from './research';
import { Empty, ErrorMessage, ProjectLink } from './shared';
import styles from './mentions.module.css';

type Props = { project: Project; base: string };
const pageSize = 20;

function projectPath(project: Project) {
  return 'projects/' + encodeURIComponent(project.id);
}

export function Mentions({ project, base }: Props) {
  const questions = useQuery({
    queryKey: ['buyer-questions', project.id],
    queryFn: ({ signal }) =>
      research<BuyerQuestions>(projectPath(project) + '/buyer-questions', 'GET', undefined, undefined, signal),
  });
  const providers = useProviders();
  const saved = questions.data?.questions.length ?? 0;
  const revision = questions.data?.revision ?? 0;
  return (
    <div className="stack">
      <QuestionsPanel project={project} base={base} data={questions.data ?? null} loading={questions.isPending}
        error={questions.error} providers={providers.data ?? []} />
      {saved > 0 && <TrackPanel project={project} base={base} revision={revision} providers={providers.data ?? null}
        loading={providers.isPending} error={providers.error} />}
      <CitedPagesPanel project={project} base={base} />
      <Prospects project={project} base={base} />
      <Pitches project={project} base={base} />
    </div>
  );
}

function QuestionsPanel({ project, base, data, loading, error, providers }: {
  project: Project; base: string; data: BuyerQuestions | null; loading: boolean; error: unknown; providers: Provider[];
}) {
  const [editing, setEditing] = useState(false);
  const [paused, setPaused] = useState(0);
  const neverSaved = data?.revision === 0;
  const open = editing || neverSaved;
  let close: (() => void) | undefined;
  if (!neverSaved) close = () => setEditing(false);
  const pausedNotice = !open && paused > 0;
  function edit() {
    setPaused(0);
    setEditing(true);
  }
  return (
    <section className="panel" aria-labelledby="buyer-questions-title">
      <div className="panel-title">
        <h2 id="buyer-questions-title">Buyer questions</h2>
        {data && !open && <button className="text-button" onClick={edit}>Edit questions</button>}
      </div>
      <p className={styles.intro}>
        What a buyer asks an answer engine before they know your product. Pinler asks these questions on a schedule and
        keeps which pages the answers cite.
      </p>
      <ErrorMessage error={error} />
      {loading && <p role="status">Loading buyer questions…</p>}
      {data && open && (
        <QuestionsForm project={project} data={data} onEditing={setEditing} onDone={close} onPaused={setPaused} />
      )}
      {pausedNotice && (
        <p className="notice" role="status">
          {pausedLine(paused)} <ProjectLink base={base} route="schedules">Resume them under Schedules</ProjectLink>
        </p>
      )}
      {data && !open && <SavedQuestions data={data} providers={providers} />}
    </section>
  );
}

function SavedQuestions({ data, providers }: { data: BuyerQuestions; providers: Provider[] }) {
  const providerName = (id: string) => providers.find(provider => provider.id === id)?.name ?? id;
  let competitors = 'No competitors named. Name their sites to see which cited pages favor them.';
  if (data.competitors.length) competitors = 'Read against ' + data.competitors.join(', ') + '.';
  return (
    <div className={styles.saved}>
      {!data.questions.length && <p className="muted">No questions saved. Edit the list to add some.</p>}
      {data.questions.length > 0 && (
        <ol className={styles.questions}>
          {data.questions.map(item => (
            <li key={item.question}>
              <span>{item.question}</span>
              {!item.routes.length && <span className={styles.route}>Not asked on a schedule yet.</span>}
              {item.routes.map(route => (
                <span key={route.watchId} className={styles.route}>{routeLine(route, providerName(route.providerId))}</span>
              ))}
            </li>
          ))}
        </ol>
      )}
      <p className="muted">{competitors}</p>
    </div>
  );
}

function textKey(text: string) {
  return text.trim().toLowerCase().replace(/\s+/g, ' ');
}

function formProblem(questions: string[], competitors: string[]) {
  const extraQuestions = questions.length - mentionLimits.questions;
  if (extraQuestions > 0) return 'Keep 50 questions at most: remove ' + extraQuestions + '.';
  const long = questions.find(question => question.length > mentionLimits.questionLength);
  if (long) return 'Keep each question to 300 characters. This one is longer: "' + long.slice(0, 60) + '…"';
  const extraCompetitors = competitors.length - mentionLimits.competitors;
  if (extraCompetitors > 0) return 'Name 10 competitors at most: remove ' + extraCompetitors + '.';
  return null;
}

function QuestionsForm({ project, data, onEditing, onDone, onPaused }: {
  project: Project; data: BuyerQuestions; onEditing: (editing: boolean) => void; onDone?: () => void;
  onPaused: (paused: number) => void;
}) {
  const client = useQueryClient();
  const [opened] = useState(data.revision);
  // After a save is refused as stale, the list is read again and the typed text is kept: the next save goes against
  // the revision just read.
  const [refused, setRefused] = useState<number | null>(null);
  const reread = refused !== null && data.revision !== refused;
  let revision = opened;
  if (reread) revision = data.revision;
  const [questionText, setQuestionText] = useState(data.questions.map(item => item.question).join('\n'));
  const [competitorText, setCompetitorText] = useState(data.competitors.join('\n'));
  const [problem, setProblem] = useState<string | null>(null);
  const questions = linesOf(questionText);
  const competitors = linesOf(competitorText);
  const removals = scheduledRemovals(data, questions);
  const save = useMutation({
    mutationFn: (sent: number) => research<SavedBuyerQuestions>(projectPath(project) + '/buyer-questions', 'PUT',
      { revision: sent, questions, competitors }),
    onSuccess: saved => {
      const { paused, ...view } = saved;
      client.setQueryData(['buyer-questions', project.id], view);
      void client.invalidateQueries({ queryKey: ['cited-pages', project.id] });
      if (paused) void client.invalidateQueries({ queryKey: ['schedules', project.id] });
      onPaused(paused);
      onEditing(false);
    },
    onError: (failure, sent) => {
      const stale = failure instanceof ApiError && failure.status === 409;
      if (!stale) return;
      setRefused(sent);
      onEditing(true);
      void client.invalidateQueries({ queryKey: ['buyer-questions', project.id] });
    },
  });
  const staleError = save.error instanceof ApiError && save.error.status === 409;
  let error = save.error;
  if (reread && staleError) error = null;
  let saveLabel = 'Save questions';
  if (save.isPending) saveLabel = 'Saving…';
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const found = formProblem(questions, competitors);
    setProblem(found);
    if (!found) save.mutate(revision);
  }
  function add(list: string[]) {
    const known = new Set(questions.map(textKey));
    const fresh = list.filter(question => !known.has(textKey(question)));
    setQuestionText([...questions, ...fresh].join('\n'));
  }
  return (
    <form className={styles.form} onSubmit={submit}>
      <div className={styles.fields}>
        <label>
          <span className={styles.label}>
            Questions, one per line
            <span className={styles.count}>{questions.length} of {mentionLimits.questions}</span>
          </span>
          <textarea rows={8} value={questionText} placeholder="Which salon booking app is best for a small team?"
            onChange={event => setQuestionText(event.target.value)} />
        </label>
        <label>
          <span className={styles.label}>
            Competitor sites, one per line
            <span className={styles.count}>{competitors.length} of {mentionLimits.competitors}</span>
          </span>
          <textarea rows={8} value={competitorText} placeholder="acme.com"
            onChange={event => setCompetitorText(event.target.value)} />
        </label>
      </div>
      <p className="muted">
        Leave your product&apos;s name out: a question that names it shows whether engines remember you, not whether they
        find you.
      </p>
      <Suggestions project={project} questions={questions} onAdd={add} />
      {removals > 0 && <p className="notice" role="status">{removalLine(removals)}</p>}
      {problem && <p className="notice error" role="alert">{problem}</p>}
      {reread && (
        <p className="notice" role="status">
          These questions changed since you opened them. Save again to keep this list, or cancel to see the saved one.
        </p>
      )}
      <ErrorMessage error={error} />
      <div className={styles.actions}>
        <button className="primary" disabled={save.isPending}>{saveLabel}</button>
        {onDone && <button type="button" className="quiet" onClick={onDone}>Cancel</button>}
      </div>
    </form>
  );
}

const sourceLabels = { keyword: 'From keyword research', category: 'From a product category', competitor: 'From a competitor' };

function Suggestions({ project, questions, onAdd }: {
  project: Project; questions: string[]; onAdd: (list: string[]) => void;
}) {
  const suggest = useMutation({
    mutationFn: () => research<QuestionSuggestions>(projectPath(project) + '/buyer-questions/suggestions', 'POST', {}),
  });
  const known = new Set(questions.map(textKey));
  const list = suggest.data?.suggestions ?? [];
  const waiting = list.filter(item => !known.has(textKey(item.question)));
  let suggestLabel = 'Suggest questions';
  if (suggest.isPending) suggestLabel = 'Suggesting…';
  return (
    <div className={styles.suggestions}>
      <div className={styles.actions}>
        <button type="button" className="quiet" disabled={suggest.isPending} onClick={() => suggest.mutate()}>
          {suggestLabel}
        </button>
        {waiting.length > 1 && (
          <button type="button" className="text-button" onClick={() => onAdd(waiting.map(item => item.question))}>
            Add all {waiting.length}
          </button>
        )}
      </div>
      <ErrorMessage error={suggest.error} />
      {suggest.isSuccess && !list.length && (
        <p className="muted">No new questions to suggest. Every idea is already in the list.</p>
      )}
      {list.length > 0 && (
        <ul className={styles.suggested} aria-label="Suggested questions">
          {list.map(item => {
            const added = known.has(textKey(item.question));
            return (
              <li key={item.question}>
                <div>
                  <span>{item.question}</span>
                  <span className={styles.route}>{sourceLabels[item.source]}: {item.basis}</span>
                </div>
                {added && <span className="muted">Added</span>}
                {!added && (
                  <button type="button" className="text-button" aria-label={'Add ' + item.question}
                    onClick={() => onAdd([item.question])}>
                    Add
                  </button>
                )}
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}

// The route as the research form knows it, asking only for the fields the questions do not fill.
function withRouteFields(provider: Provider): Provider {
  const operation = provider.operations?.answers;
  if (!operation) return provider;
  return { ...provider, operations: { ...provider.operations, answers: { ...operation, fields: routeFields(provider) } } };
}

function TrackPanel({ project, base, revision, providers, loading, error }: {
  project: Project; base: string; revision: number; providers: Provider[] | null; loading: boolean; error: unknown;
}) {
  const routes = liveAnswerRoutes(providers ?? []);
  const [changed, setChanged] = useState(false);
  return (
    <section className="panel" aria-labelledby="track-questions-title">
      <div className="panel-title">
        <h2 id="track-questions-title">Ask them on a schedule</h2>
      </div>
      <ErrorMessage error={error} />
      {loading && <p role="status">Loading answer routes…</p>}
      {providers && !routes.length && (
        <Empty title="No live answer route connected">
          <p>Connect a provider that asks answer engines live. An import only records an answer you already have.</p>
          <ProjectLink base={base} route="providers">Manage providers</ProjectLink>
        </Empty>
      )}
      {routes.length > 0 && (
        <TrackForm key={revision} project={project} routes={routes} revision={revision} changed={changed}
          onChanged={setChanged} />
      )}
    </section>
  );
}

// Remounted for each revision of the questions, so a preview never outlives the list it counted.
function TrackForm({ project, routes, revision, changed, onChanged }: {
  project: Project; routes: Provider[]; revision: number; changed: boolean; onChanged: (changed: boolean) => void;
}) {
  const client = useQueryClient();
  const [providerId, setProviderId] = useState(routes[0]!.id);
  const [interval, setIntervalMinutes] = useState(defaultTrackingInterval);
  const provider = routes.find(route => route.id === providerId) ?? routes[0]!;
  const route = withRouteFields(provider);
  const send = useMutation({
    mutationFn: ({ form, confirm }: { form: HTMLFormElement; confirm: boolean }) => {
      const { input } = researchPayload(route, 'answers', new FormData(form));
      return research<TrackingPreview>(projectPath(project) + '/buyer-questions/track', 'POST',
        { providerId: provider.id, options: input, intervalMinutes: interval, confirm, revision });
    },
    onMutate: () => onChanged(false),
    onSuccess: result => {
      const applied = result.tracked.length + result.updated.length;
      if (!applied) return;
      void client.invalidateQueries({ queryKey: ['buyer-questions', project.id] });
      void client.invalidateQueries({ queryKey: ['schedules', project.id] });
      void client.invalidateQueries({ queryKey: ['watchlist', project.id] });
    },
    onError: failure => {
      const stale = failure instanceof ApiError && failure.status === 409;
      if (!stale) return;
      onChanged(true);
      void client.invalidateQueries({ queryKey: ['buyer-questions', project.id] });
    },
  });
  const result = send.data;
  const applied = (result?.tracked.length ?? 0) + (result?.updated.length ?? 0);
  const confirmed = applied > 0;
  const waiting = (result?.toTrack ?? 0) + (result?.toUpdate ?? 0);
  const canConfirm = !!result && !confirmed && waiting > 0;
  let buttonLabel = 'Preview the runs';
  if (canConfirm) buttonLabel = confirmLabel(result);
  if (send.isPending && canConfirm) buttonLabel = 'Scheduling…';
  if (send.isPending && !canConfirm) buttonLabel = 'Checking…';
  let error = send.error;
  if (changed) error = null;
  function submit(event: FormEvent<HTMLFormElement>, confirm: boolean) {
    event.preventDefault();
    const form = event.currentTarget;
    if (form.reportValidity()) send.mutate({ form, confirm });
  }
  function restart() {
    send.reset();
    onChanged(false);
  }
  return (
    <form className={styles.form} onChange={restart} onSubmit={event => submit(event, canConfirm)}>
      <div className="form-row">
        <label>
          Answer route
          <select value={provider.id} onChange={event => setProviderId(event.target.value)}>
            {routes.map(item => <option key={item.id} value={item.id}>{item.name}</option>)}
          </select>
        </label>
        <label>
          Ask
          <select value={interval} onChange={event => setIntervalMinutes(Number(event.target.value))}>
            {trackingIntervals.map(item => <option key={item.minutes} value={item.minutes}>{item.label}</option>)}
          </select>
        </label>
      </div>
      <div key={provider.id} className={styles.routeFields}>
        <ProviderFields provider={route} capability="answers" />
      </div>
      <p className="muted">
        Every scheduled run can cost money on this route. Preview the runs first: nothing is scheduled until you confirm.
      </p>
      {result && !confirmed && <p className="notice" role="status">{previewLine(result)}</p>}
      {canConfirm && <EstimateNotice estimate={result.estimate} />}
      {result && confirmed && <p className="notice" role="status">{trackedLine(result)}</p>}
      {changed && (
        <p className="notice" role="status">
          The questions changed since the preview, so nothing was scheduled. Preview the runs again.
        </p>
      )}
      <ErrorMessage error={error} />
      <div className={styles.actions}>
        <button className="primary" disabled={send.isPending}>{buttonLabel}</button>
      </div>
    </form>
  );
}

function countOf(count: number, one: string, many: string) {
  if (count === 1) return count + ' ' + one;
  return count + ' ' + many;
}

const ownerFilters: { value: '' | PageOwner; label: string }[] = [
  { value: '', label: 'All pages' },
  { value: 'other', label: 'Other sites' },
  { value: 'competitor', label: 'Competitors' },
  { value: 'project', label: 'Your site' },
];

function pagesPath(project: Project, owner: '' | PageOwner, days: number, offset: number) {
  const query = new URLSearchParams({ days: String(days), limit: String(pageSize), offset: String(offset) });
  if (owner) query.set('owner', owner);
  return projectPath(project) + '/cited-pages?' + query.toString();
}

function CitedPagesPanel({ project, base }: Props) {
  const [owner, setOwner] = useState<'' | PageOwner>('');
  const [days, setDays] = useState(90);
  const [offset, setOffset] = useState(0);
  const pages = useQuery({
    queryKey: ['cited-pages', project.id, owner, days, offset],
    queryFn: ({ signal }) => research<CitedPages>(pagesPath(project, owner, days, offset), 'GET', undefined, undefined,
      signal),
  });
  const list = pages.data;
  const shown = list?.pages.length ?? 0;
  const filtered = owner !== '';
  const hasMore = !!list && list.offset + shown < list.total;
  return (
    <section className="panel" aria-labelledby="cited-pages-title">
      <div className="panel-title">
        <h2 id="cited-pages-title">Pages answers cite</h2>
        {list && shown > 0 && <span className="counter">{pageRange(list, shown)}</span>}
      </div>
      <p className={styles.intro}>
        The pages engines cite when they answer your project&apos;s questions, cited for the most questions first. Read a
        page to see whether it names you or your competitors.
      </p>
      <div className={'form-row ' + styles.filters}>
        <label>
          Whose page
          <select value={owner} onChange={event => { setOwner(event.target.value as '' | PageOwner); setOffset(0); }}>
            {ownerFilters.map(item => <option key={item.value} value={item.value}>{item.label}</option>)}
          </select>
        </label>
        <label>
          Cited in the last
          <select value={days} onChange={event => { setDays(Number(event.target.value)); setOffset(0); }}>
            {pageWindows.map(window => <option key={window} value={window}>{window} days</option>)}
          </select>
        </label>
      </div>
      <ErrorMessage error={pages.error} />
      {pages.isPending && <p role="status">Loading cited pages…</p>}
      {list && !shown && !filtered && (
        <Empty title="No cited pages yet">
          <p>
            Pages show here once answers to your questions cite them. Schedule the buyer questions above, or import an
            answer you captured under New research.
          </p>
        </Empty>
      )}
      {list && !shown && filtered && <p className="muted">No pages match these filters in the last {days} days.</p>}
      {list && shown > 0 && (
        <ul className={styles.pages}>
          {list.pages.map(page => <CitedPageRow key={page.pageId} project={project} base={base} page={page} />)}
        </ul>
      )}
      {list && (offset > 0 || hasMore) && (
        <div className="pager">
          <button className="quiet" disabled={offset === 0} onClick={() => setOffset(Math.max(0, offset - pageSize))}>
            Previous
          </button>
          <button className="quiet" disabled={!hasMore} onClick={() => setOffset(offset + pageSize)}>Next</button>
        </div>
      )}
    </section>
  );
}

function ownerLine(page: CitedPage) {
  if (page.owner === 'competitor' && page.competitor) return ownerLabels.competitor + ' · ' + page.competitor;
  return ownerLabels[page.owner];
}

function citedLine(page: CitedPage) {
  let times = page.citations + ' times';
  if (page.citations === 1) times = 'once';
  return 'Cited ' + times + ' for ' + countOf(page.questionCount, 'question', 'questions');
}

// The page's link already reads as its host when the answers gave it no title, so the host is not repeated.
function metaLine(page: CitedPage) {
  const parts: string[] = [];
  const titled = !!page.title && page.title !== page.host;
  if (titled) parts.push(page.host);
  parts.push(citedLine(page));
  if (page.engines.length) parts.push(page.engines.join(', '));
  parts.push('Last cited ' + displayTime(page.lastCitedAt));
  return parts.join(' · ');
}

function CitedPageRow({ project, base, page }: { project: Project; base: string; page: CitedPage }) {
  const client = useQueryClient();
  const read = useMutation({
    mutationFn: () => research(projectPath(project) + '/cited-pages/' + page.pageId + '/check', 'POST', {}),
    onSuccess: () => client.invalidateQueries({ queryKey: ['cited-pages', project.id] }),
  });
  const misses = missesProduct(page.check);
  const more = page.questionCount - page.questions.length;
  let readLabel = 'Read the page';
  if (page.check) readLabel = 'Read again';
  if (read.isPending) readLabel = 'Reading…';
  return (
    <li className={styles.page}>
      <div className={styles.pageHead}>
        <a className="row-title" href={page.url} target="_blank" rel="noopener noreferrer" title={page.url}>
          {page.title ?? page.host}
        </a>
        <span className={styles.owner} data-owner={page.owner}>{ownerLine(page)}</span>
        {misses && <span className={styles.misses}>Leaves you out</span>}
      </div>
      <p className={styles.meta}>{metaLine(page)}</p>
      <details className={styles.asked}>
        <summary>Questions</summary>
        <ul>
          {page.questions.map(question => <li key={question}>{question}</li>)}
          {more > 0 && <li className="muted">And {more} more</li>}
        </ul>
      </details>
      <div className={styles.reading}>
        {page.check && (
          <div>
            {readingLines(page.check, page.url).map(line => <p key={line}>{line}</p>)}
            <p className="muted">Read {displayTime(page.check.checkedAt)}</p>
          </div>
        )}
        <div className={styles.actions}>
          <button type="button" className="quiet" disabled={read.isPending} onClick={() => read.mutate()}>
            {readLabel}
          </button>
          <Link className="text-link" href={base + '/runs/' + page.evidence.runId}>Latest answer</Link>
        </div>
      </div>
      <ErrorMessage error={read.error} />
    </li>
  );
}
