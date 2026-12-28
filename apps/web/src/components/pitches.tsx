'use client';
import { useState, type FormEvent } from 'react';
import Link from 'next/link';
import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ApiError, collectPages, research } from '../lib/client';
import { downloadFile, outreachReportCsv } from '../lib/export';
import { pageRange } from '../lib/mentions';
import { displayTime, safeUrl, type Project } from '../lib/models';
import {
  approveHint, batchApprovalLine, blockingChecks, contactKindLabels, contactsLine, copyText, fieldsOf, handoffLine, hasChanges, kindLabels,
  originLabels, pitchChanges, pitchCount, pitchesQuery, pitchKinds, pitchLimits, pitchMovedLine, pitchName, pitchStateLabels,
  pitchStates, readyForBatch, roleAddressHint, roleAddressLabel, sendRouteLabels, sendRoutes, senderFields, senderInput,
  senderSavedLine, sentInput, writingLine, writingUnderway,
  type ContactPoint, type OutreachSenderSaved, type OutreachSenderSettings, type Pitch, type PitchChanges,
  type PitchBatchApproval, type PitchDetail, type PitchFields, type PitchHandoff, type PitchList, type PitchSendRoute, type PitchState,
  type ProspectContacts, type SenderFields,
} from '../lib/pitches';
import {
  dueThreads, followUpDueFor, followUpLimits, followUpSettingsLine, followUpsDueLine, placementValue, preparedFollowUpsLine, replyMaxLength, settableState,
  settableThreadStates, threadBadge, threadLine,
  threadStateLabels, type FollowUpSettings, type OutreachReply, type OutreachReportLine, type OutreachThread, type OutreachThreadList, type OutreachThreadDetail, type SettableThreadState,
} from '../lib/outreach';
import { prospectName, prospectsQuery, type ProspectList } from '../lib/prospects';
import type { Writer } from '../lib/content';
import { Checks } from './content-articles';
import { useWriters } from './content-writing';
import { CopyButton, Empty, ErrorMessage, ProjectLink } from './shared';
import content from './content.module.css';
import mentions from './mentions.module.css';
import prospects from './prospects.module.css';
import submissionStyles from './submissions.module.css';
import styles from './pitches.module.css';

type Props = { project: Project; base: string };
type Client = ReturnType<typeof useQueryClient>;
type OnChanged = (pitch: Pitch) => void;
const pageSize = 20;
const shortlistLimit = 200;
const writingPoll = 2000;

function projectPath(project: Project) {
  return 'projects/' + encodeURIComponent(project.id);
}

function pitchPath(project: Project, pitchId: string) {
  return projectPath(project) + '/pitches/' + pitchId;
}

// One page of the largest size covers the sent pitches of almost every project; a row whose thread falls beyond it
// shows no badge.
const threadPageSize = 200;

function threadsKey(project: Project) {
  return ['outreach-threads', project.id];
}

function useThreads(project: Project) {
  const threads = useQuery({
    queryKey: threadsKey(project),
    queryFn: ({ signal }) => research<OutreachThreadList>(projectPath(project) + '/outreach?limit=' + threadPageSize,
      'GET', undefined, undefined, signal),
  });
  const byId = new Map<string, OutreachThread>();
  for (const thread of threads.data?.threads ?? []) byId.set(thread.id, thread);
  const followUpsDue = threads.data?.followUpsDue ?? 0;
  return { byId, followUpsDue };
}

// The route returns the draft already open in a thread, so preparing again after a partial failure is safe.
function usePrepareFollowUps(project: Project, due: OutreachThread[], onDone: (count: number) => void) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: async () => {
      for (const thread of due) {
        await research<Pitch>(threadPath(project, thread.id) + '/follow-up', 'POST');
      }
      return due.length;
    },
    onSuccess: onDone,
    onSettled: () => invalidatePitches(client, project),
  });
}

function useOutreachReport(project: Project) {
  return useMutation({
    mutationFn: () => collectPages<OutreachReportLine>(projectPath(project) + '/outreach/report'),
    onSuccess: lines => {
      const csv = outreachReportCsv(lines);
      downloadFile('outreach-report-' + project.id + '.csv', csv, 'text/csv;charset=utf-8');
    },
  });
}

// Only sent rows carry the chip: a draft follow-up or answer belongs to a thread that is still open.
function threadOf(threads: Map<string, OutreachThread>, pitch: Pitch) {
  if (pitch.state !== 'sent') return undefined;
  if (!pitch.threadId) return undefined;
  return threads.get(pitch.threadId);
}

// Marking a pitch sent opens its thread, so the thread list behind the chips and the due count is read again too.
function invalidatePitches(client: Client, project: Project) {
  void client.invalidateQueries({ queryKey: threadsKey(project) });
  return client.invalidateQueries({ queryKey: ['pitches', project.id] });
}

// The routes that change a pitch answer without the page text, which never changes after the pitch was prepared.
function keepPitch(client: Client, project: Project, saved: Pitch) {
  client.setQueryData<PitchDetail>(['pitch', project.id, saved.id], current => {
    const pageText = current?.pageText ?? null;
    return { ...saved, pageText };
  });
}

function useHandoff(project: Project, pitch: Pitch, enabled: boolean) {
  return useQuery({
    queryKey: ['pitch-handoff', project.id, pitch.id, pitch.contentHash],
    queryFn: ({ signal }) => research<PitchHandoff>(pitchPath(project, pitch.id) + '/handoff', 'GET', undefined,
      undefined, signal),
    enabled,
  });
}

function isOpenState(state: PitchState) {
  return state === 'draft' || state === 'approved';
}

function stateClass(state: PitchState) {
  const done = state === 'approved' || state === 'sent';
  if (done) return prospects.shortlisted;
  return mentions.owner;
}

function rowLine(pitch: Pitch) {
  const parts = [kindLabels[pitch.kind]];
  let recipient = 'No address yet';
  if (pitch.recipient) recipient = 'To ' + pitch.recipient;
  parts.push(recipient);
  let when = 'Changed ' + displayTime(pitch.updatedAt);
  if (pitch.sentAt) when = 'Sent ' + displayTime(pitch.sentAt);
  parts.push(when);
  return parts.join(' · ');
}

export function Pitches({ project, base }: Props) {
  const client = useQueryClient();
  const [state, setState] = useState<PitchState>('draft');
  const [offset, setOffset] = useState(0);
  const [openId, setOpenId] = useState<string | null>(null);
  const [moved, setMoved] = useState<string | null>(null);
  const threads = useThreads(project);
  const report = useOutreachReport(project);
  const list = useQuery({
    queryKey: ['pitches', project.id, state, offset],
    queryFn: ({ signal }) => research<PitchList>(projectPath(project) + '/pitches?'
      + pitchesQuery(state, pageSize, offset), 'GET', undefined, undefined, signal),
    placeholderData: keepPreviousData,
  });
  // A pitch still open stays in view under its new state; a sent or skipped one leaves the list with a line.
  function follow(pitch: Pitch) {
    setMoved(null);
    if (isOpenState(pitch.state)) {
      setOpenId(pitch.id);
      if (pitch.state !== state) {
        setState(pitch.state);
        setOffset(0);
      }
    } else {
      setOpenId(null);
      setMoved(pitchMovedLine(pitch));
    }
    return invalidatePitches(client, project);
  }
  function showSent() {
    setMoved(null);
    setOpenId(null);
    setState('sent');
    setOffset(0);
  }
  function toggle(id: string) {
    setMoved(null);
    if (openId === id) {
      setOpenId(null);
      return;
    }
    setOpenId(id);
  }
  const data = list.data;
  const shown = data?.pitches.length ?? 0;
  const known = !!data && pitchStates.some(item => data.counts[item] > 0);
  const hasMore = !!data && data.offset + shown < data.total;
  const paged = offset > 0 || hasMore;
  const showPager = !!data && paged;
  const noneInState = known && !shown;
  const listed = !!data && shown > 0;
  const noPitches = !!data && !known;
  const showDue = threads.followUpsDue > 0;
  const hasThreads = threads.byId.size > 0;
  const due = dueThreads([...threads.byId.values()]);
  const followUps = usePrepareFollowUps(project, due, count => {
    setOpenId(null);
    setState('draft');
    setOffset(0);
    setMoved(preparedFollowUpsLine(count));
  });
  const offerSent = state !== 'sent';
  const offerPrepare = due.length > 0;
  const bothOffers = offerSent && offerPrepare;
  let prepareLabel = 'Prepare the follow-ups';
  if (followUps.isPending) prepareLabel = 'Preparing…';
  const ready = (data?.pitches ?? []).filter(readyForBatch);
  const showBatch = state === 'draft' && ready.length > 1;
  function approvedSeveral(line: string) {
    setOpenId(null);
    setMoved(line);
  }
  return (
    <section className="panel" aria-labelledby="pitches-title">
      <div className="panel-title">
        <h2 id="pitches-title">Pitches</h2>
        <div className={submissionStyles.titleActions}>
          {listed && <span className="counter">{pageRange(data, shown)}</span>}
          {hasThreads && (
            <Link className="text-button" href={'/print/outreach/' + encodeURIComponent(project.id)}>Print report</Link>
          )}
          {hasThreads && (
            <button type="button" className="text-button" disabled={report.isPending} onClick={() => report.mutate()}>
              Download outreach CSV
            </button>
          )}
        </div>
      </div>
      <p className={mentions.intro}>
        A short e-mail to whoever runs a shortlisted page, asking for the mention. Pinler lists the contacts the page
        shows and checks every quote against the page. Nothing goes out until you approve the exact text and send it
        from your own mail app.
      </p>
      <details className={prospects.more}>
        <summary>Sender</summary>
        <Sender project={project} />
      </details>
      <details className={prospects.more}>
        <summary>Follow-ups</summary>
        <FollowUps project={project} />
      </details>
      <NewPitch project={project} onPrepared={follow} />
      {known && (
        <div className={'form-row ' + mentions.filters + ' ' + prospects.filters}>
          <label>
            Show
            <select value={state} onChange={event => {
              setState(event.target.value as PitchState);
              setOffset(0);
              setOpenId(null);
              setMoved(null);
            }}>
              {pitchStates.map(item => (
                <option key={item} value={item}>{pitchStateLabels[item]} ({data.counts[item]})</option>
              ))}
            </select>
          </label>
        </div>
      )}
      {showBatch && (
        <details className={prospects.more}>
          <summary>Approve several ({ready.length})</summary>
          <ApproveSeveral project={project} pitches={ready} onDone={approvedSeveral} />
        </details>
      )}
      {moved && <p className="notice" role="status">{moved}</p>}
      {showDue && (
        <p className="notice">
          {followUpsDueLine(threads.followUpsDue)}{' '}
          {offerSent && <button type="button" className="text-button" onClick={showSent}>Show sent pitches</button>}
          {bothOffers && ' · '}
          {offerPrepare && (
            <button type="button" className="text-button" disabled={followUps.isPending} onClick={() => followUps.mutate()}>
              {prepareLabel}
            </button>
          )}
        </p>
      )}
      <ErrorMessage error={list.error ?? report.error ?? followUps.error} />
      {list.isPending && <p role="status">Loading pitches…</p>}
      {noPitches && (
        <Empty title="No pitches yet">
          <p>
            Prepare one above for a shortlisted prospect. Nothing leaves Pinler: you approve the text, then send it from
            your own mail app.
          </p>
        </Empty>
      )}
      {noneInState && <p className="muted">No {pitchStateLabels[state].toLowerCase()} pitches.</p>}
      {listed && (
        <ul className={mentions.pages}>
          {data.pitches.map(item => (
            <PitchRow key={item.id} project={project} base={base} pitch={item} thread={threadOf(threads.byId, item)}
              open={openId === item.id} onToggle={() => toggle(item.id)} onChanged={follow} />
          ))}
        </ul>
      )}
      {showPager && (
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

function NewPitch({ project, onPrepared }: { project: Project; onPrepared: OnChanged }) {
  const client = useQueryClient();
  const [choice, setChoice] = useState('');
  const shortlisted = useQuery({
    queryKey: ['prospects', project.id, 'pitch-choices'],
    queryFn: ({ signal }) => research<ProspectList>(projectPath(project) + '/prospects?'
      + prospectsQuery('shortlisted', '', shortlistLimit, 0), 'GET', undefined, undefined, signal),
  });
  const prepare = useMutation({
    mutationFn: (prospectId: string) => research<Pitch>(projectPath(project) + '/pitches', 'POST', { prospectId }),
    // Preparing an open pitch again may read its page again, so an open editor reads the pitch again too.
    onSuccess: prepared => {
      void client.invalidateQueries({ queryKey: ['pitch', project.id, prepared.id] });
      return onPrepared(prepared);
    },
  });
  const choices = shortlisted.data?.prospects ?? [];
  const chosen = choices.find(item => item.id === choice) ?? choices[0];
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (chosen) prepare.mutate(chosen.id);
  }
  let label = 'Prepare a pitch';
  if (prepare.isPending) label = 'Preparing…';
  const none = !!shortlisted.data && !choices.length;
  return (
    <div className={styles.new}>
      <h3>New pitch</h3>
      <ErrorMessage error={shortlisted.error} />
      {shortlisted.isPending && <p role="status">Loading shortlisted prospects…</p>}
      {none && (
        <p className="muted">
          No prospect is shortlisted. Shortlist a page under Prospects first: a pitch goes only to a page you chose.
        </p>
      )}
      {chosen && (
        <form className={styles.inline} onSubmit={submit}>
          <label>
            Shortlisted prospect
            <select value={chosen.id} onChange={event => setChoice(event.target.value)}>
              {choices.map(item => <option key={item.id} value={item.id}>{prospectName(item)}</option>)}
            </select>
          </label>
          <button className="primary" disabled={prepare.isPending}>{label}</button>
        </form>
      )}
      <ErrorMessage error={prepare.error} />
    </div>
  );
}

function PitchRow({ project, base, pitch, thread, open, onToggle, onChanged }: {
  project: Project; base: string; pitch: Pitch; thread?: OutreachThread; open: boolean; onToggle: () => void;
  onChanged: OnChanged;
}) {
  let toggleLabel = 'Open';
  if (open) toggleLabel = 'Close';
  return (
    <li className={mentions.page}>
      <div className={mentions.pageHead}>
        <a className="row-title" href={pitch.prospect.address} target="_blank" rel="noopener noreferrer"
          title={pitch.prospect.address}>
          {pitchName(pitch)}
        </a>
        <span className={stateClass(pitch.state)}>{pitchStateLabels[pitch.state]}</span>
        {thread && <span className={mentions.owner}>{threadBadge(thread)}</span>}
      </div>
      <div className={mentions.reading}>
        <p className={mentions.meta}>{rowLine(pitch)}</p>
        <div className={mentions.actions}>
          <button type="button" className="text-button" aria-expanded={open} onClick={onToggle}
            aria-label={toggleLabel + ' the pitch for ' + pitchName(pitch)}>
            {toggleLabel}
          </button>
        </div>
      </div>
      {open && <PitchEditor project={project} base={base} pitchId={pitch.id} onChanged={onChanged} />}
    </li>
  );
}

// Every text is shown in full next to its box. Each is approved by the hash it had when its box was ticked, so a text
// that changes afterwards, after a refetch for instance, is refused as stale instead of approved unread.
function ApproveSeveral({ project, pitches, onDone }: {
  project: Project; pitches: Pitch[]; onDone: (line: string) => void;
}) {
  const client = useQueryClient();
  const [ticked, setTicked] = useState<Record<string, string>>({});
  const picked = pitches.filter(item => item.id in ticked);
  const approve = useMutation({
    mutationFn: () => research<PitchBatchApproval>(projectPath(project) + '/pitches/approve', 'POST',
      { pitches: picked.map(item => ({ pitchId: item.id, contentHash: ticked[item.id] })) }),
    onSuccess: result => {
      const names = new Map(pitches.map(item => [item.id, pitchName(item)]));
      setTicked({});
      onDone(batchApprovalLine(result, names));
      return invalidatePitches(client, project);
    },
  });
  function flip(item: Pitch) {
    const next = { ...ticked };
    if (item.id in ticked) {
      delete next[item.id];
    } else {
      next[item.id] = item.contentHash;
    }
    setTicked(next);
  }
  function changedAfterTick(item: Pitch) {
    const tickedHash = ticked[item.id];
    if (!tickedHash) return false;
    return tickedHash !== item.contentHash;
  }
  let label = 'Approve the pitches you tick';
  if (picked.length) label = 'Approve ' + pitchCount(picked.length);
  if (approve.isPending) label = 'Approving…';
  return (
    <div className={styles.batch}>
      <p className="muted">
        Read each text and tick the ones you approve. Each is approved exactly as shown here; one that changed since
        stays a draft.
      </p>
      <ul>
        {pitches.map(item => (
          <li key={item.id} className={styles.section}>
            <label className="check">
              <input type="checkbox" checked={item.id in ticked} disabled={approve.isPending}
                onChange={() => flip(item)} />
              Approve the pitch for {pitchName(item)}
            </label>
            {changedAfterTick(item) && (
              <p className="notice">This text changed after you ticked it. Untick it and read it again.</p>
            )}
            <p className={mentions.meta}>To {item.recipient ?? 'no address yet'}. Subject: {item.subject}</p>
            <pre className={styles.text}>{item.body}</pre>
            <Footer footer={item.footer} />
            <Checks checks={item.checks} />
          </li>
        ))}
      </ul>
      <div className={mentions.actions}>
        <button className="primary" disabled={!picked.length || approve.isPending} onClick={() => approve.mutate()}>
          {label}
        </button>
      </div>
      <ErrorMessage error={approve.error} />
    </div>
  );
}

function PitchEditor({ project, base, pitchId, onChanged }: {
  project: Project; base: string; pitchId: string; onChanged: OnChanged;
}) {
  const [stale, setStale] = useState(false);
  const detail = useQuery({
    queryKey: ['pitch', project.id, pitchId],
    queryFn: ({ signal }) => research<PitchDetail>(pitchPath(project, pitchId), 'GET', undefined, undefined, signal),
    refetchInterval: query => {
      if (writingUnderway(query.state.data?.writing)) return writingPoll;
      return false;
    },
  });
  const pitch = detail.data;
  if (detail.isPending) return <p role="status">Loading the pitch…</p>;
  if (!pitch) return <ErrorMessage error={detail.error} />;
  if (pitch.state === 'sent') return <SentPitch project={project} pitch={pitch} onChanged={onChanged} />;
  if (pitch.state === 'skipped') return <SkippedPitch pitch={pitch} />;
  // A new revision is a new text to read, so the fields start again from it.
  return (
    <PitchDraft key={pitch.revision} project={project} base={base} pitch={pitch} stale={stale}
      onSaved={() => setStale(false)}
      onStale={() => {
        setStale(true);
        void detail.refetch();
      }}
      onReload={() => void detail.refetch()}
      onChanged={onChanged} />
  );
}

function PitchDraft({ project, base, pitch, stale, onSaved, onStale, onReload, onChanged }: {
  project: Project; base: string; pitch: PitchDetail; stale: boolean; onSaved: () => void; onStale: () => void;
  onReload: () => void; onChanged: OnChanged;
}) {
  const client = useQueryClient();
  const [fields, setFields] = useState<PitchFields>(fieldsOf(pitch));
  const [skipping, setSkipping] = useState(false);
  const path = pitchPath(project, pitch.id);
  const changes = pitchChanges(pitch, fields);
  const unsaved = hasChanges(changes);
  const underway = writingUnderway(pitch.writing);
  function changed(saved: Pitch) {
    keepPitch(client, project, saved);
    return onChanged(saved);
  }
  const save = useMutation({
    mutationFn: (change: PitchChanges) => research<Pitch>(path, 'PATCH', { revision: pitch.revision, ...change }),
    onSuccess: saved => {
      onSaved();
      return changed(saved);
    },
    onError: failure => {
      const conflict = failure instanceof ApiError && failure.status === 409;
      if (conflict) onStale();
    },
  });
  const approve = useMutation({
    mutationFn: () => research<Pitch>(path + '/approve', 'POST', { contentHash: pitch.contentHash }),
    onSuccess: changed,
    onError: onReload,
  });
  const skip = useMutation({
    mutationFn: (reason: string) => research<Pitch>(path + '/skip', 'POST', { reason }),
    onSuccess: changed,
  });
  function change(name: keyof PitchFields, value: string) {
    setFields({ ...fields, [name]: value });
  }
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (unsaved) save.mutate(changes);
  }
  const busy = save.isPending || approve.isPending || skip.isPending || underway;
  const hint = approveHint(pitch, unsaved);
  const blocked = unsaved || blockingChecks(pitch.checks).length > 0;
  const dropsApproval = pitch.approved && unsaved;
  let saveLabel = 'Save the pitch';
  if (save.isPending) saveLabel = 'Saving…';
  let approveLabel = 'Approve the pitch';
  if (approve.isPending) approveLabel = 'Approving…';
  let failure: unknown = save.error;
  if (stale) failure = null;
  const written = pitch.subject !== '' || pitch.body !== '';
  return (
    <div className={styles.editor}>
      <Contacts project={project} prospectId={pitch.prospectId} recipient={pitch.recipient} disabled={busy}
        onUse={address => save.mutate({ ...changes, recipient: address })} />
      <form className={styles.section} onSubmit={submit}>
        <h4>The pitch</h4>
        {written && (
          <p className={mentions.route}>
            Version {pitch.revision}, written by {originLabels[pitch.origin]}, changed {displayTime(pitch.updatedAt)}.
          </p>
        )}
        <fieldset className={styles.fields} disabled={underway}>
          <div className="form-row">
            <label>
              Kind of request
              <select value={fields.kind} onChange={event => change('kind', event.target.value)}>
                {pitchKinds.map(kind => <option key={kind} value={kind}>{kindLabels[kind]}</option>)}
              </select>
            </label>
            <label>
              Send to
              <input type="email" value={fields.recipient} placeholder="editor@example.org"
                onChange={event => change('recipient', event.target.value)} />
            </label>
            <label>
              Greeting name
              <input value={fields.recipientName} maxLength={pitchLimits.recipientName} placeholder="Dana"
                onChange={event => change('recipientName', event.target.value)} />
            </label>
          </div>
          <label className={prospects.field}>
            Your page to propose
            <input type="url" required value={fields.targetUrl}
              onChange={event => change('targetUrl', event.target.value)} />
          </label>
          <label className={prospects.field}>
            <span className={mentions.label}>
              Subject
              <span className={mentions.count}>{fields.subject.length} of {pitchLimits.subject}</span>
            </span>
            <input value={fields.subject} maxLength={pitchLimits.subject} placeholder="A tenth app for your list"
              onChange={event => change('subject', event.target.value)} />
          </label>
          <label className={prospects.field}>
            <span className={mentions.label}>
              Message
              <span className={mentions.count}>{fields.body.length} of {pitchLimits.body}</span>
            </span>
            <textarea rows={10} value={fields.body} maxLength={pitchLimits.body}
              placeholder={'Hi Dana,\n\nYou wrote "…"'} onChange={event => change('body', event.target.value)} />
          </label>
        </fieldset>
        <Footer footer={pitch.footer} />
        <p className="muted">
          Quote the page word for word and link your page. Pinler adds the footer, and never a line saying how the
          pitch was written.
        </p>
        {stale && (
          <p className="notice" role="status">
            Someone changed this pitch since you opened it. It shows the latest version now: make your edits again.
          </p>
        )}
        <ErrorMessage error={failure} />
        <div className={mentions.actions}>
          <button className="quiet" disabled={!unsaved || busy}>{saveLabel}</button>
          {dropsApproval && <span className="muted">Saving a change drops the approval.</span>}
        </div>
      </form>
      <div className={styles.section}>
        <h4>Checks</h4>
        <Checks checks={pitch.checks} />
        {unsaved && <p className="muted">Save to check your edits.</p>}
      </div>
      {!pitch.approved && <WriteForMe project={project} base={base} pitch={pitch} disabled={busy || unsaved} />}
      {!pitch.approved && (
        <div className={styles.section}>
          <div className={mentions.actions}>
            <button className="primary" disabled={blocked || busy} onClick={() => approve.mutate()}>{approveLabel}</button>
            {!skipping && (
              <button type="button" className="text-button" disabled={busy} onClick={() => setSkipping(true)}>Skip</button>
            )}
          </div>
          {hint && <p className="muted">{hint}</p>}
          <ErrorMessage error={approve.error} />
        </div>
      )}
      {pitch.approved && (
        <Handoff project={project} pitch={pitch} skipping={skipping} onSkip={() => setSkipping(true)}
          onChanged={changed} />
      )}
      {skipping && (
        <div className={styles.section}>
          <SkipPitch pending={skip.isPending} onCancel={() => setSkipping(false)}
            onSkip={reason => skip.mutate(reason)} />
          <ErrorMessage error={skip.error} />
        </div>
      )}
      <PageText pitch={pitch} />
    </div>
  );
}

function Footer({ footer }: { footer: string }) {
  if (!footer) {
    return <p className="muted">No footer yet. Save the sender above: it says who the pitch is from.</p>;
  }
  return (
    <div className={styles.footer}>
      <span className={mentions.route}>Footer, from Sender</span>
      <p>{footer}</p>
    </div>
  );
}

function PageText({ pitch }: { pitch: PitchDetail }) {
  if (pitch.pageText === null) {
    return (
      <p className="muted">
        Pinler could not read the page when it prepared this pitch, so it cannot check quotes from it. Prepare it again
        under New pitch to read the page once more.
      </p>
    );
  }
  return (
    <details className={styles.page}>
      <summary>The page as Pinler read it</summary>
      <pre>{pitch.pageText}</pre>
    </details>
  );
}

function Contacts({ project, prospectId, recipient, disabled, onUse }: {
  project: Project; prospectId: string; recipient: string | null; disabled: boolean; onUse: (address: string) => void;
}) {
  const client = useQueryClient();
  const key = ['prospect-contacts', project.id, prospectId];
  const path = projectPath(project) + '/prospects/' + prospectId + '/contacts';
  const contacts = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => research<ProspectContacts>(path, 'GET', undefined, undefined, signal),
  });
  const refresh = useMutation({
    mutationFn: () => research<ProspectContacts>(path + '/refresh', 'POST', {}),
    onSuccess: found => client.setQueryData(key, found),
  });
  const data = contacts.data;
  let label = 'Find contacts';
  if (data?.state) label = 'Read again';
  if (refresh.isPending) label = 'Reading…';
  let line: string | null = null;
  if (data) line = contactsLine(data);
  const points = data?.contacts ?? [];
  return (
    <div className={styles.section}>
      <h4>Contacts</h4>
      <ErrorMessage error={contacts.error} />
      {contacts.isPending && <p role="status">Loading contacts…</p>}
      {line && <p className="muted">{line}</p>}
      {points.length > 0 && (
        <ul className={mentions.suggested + ' ' + styles.points} aria-label="Contacts the page shows">
          {points.map(point => (
            <ContactRow key={point.kind + ' ' + point.value} point={point} chosen={point.value === recipient}
              disabled={disabled} onUse={onUse} />
          ))}
        </ul>
      )}
      <div className={mentions.reading}>
        {data?.checkedAt && <p className="muted">Read {displayTime(data.checkedAt)}</p>}
        <div className={mentions.actions}>
          <button type="button" className="quiet" disabled={refresh.isPending} onClick={() => refresh.mutate()}>
            {label}
          </button>
        </div>
      </div>
      <ErrorMessage error={refresh.error} />
    </div>
  );
}

function shortAddress(address: string) {
  return address.replace(/^https?:\/\//, '');
}

function ContactValue({ point }: { point: ContactPoint }) {
  const isPage = point.kind === 'author-page' || point.kind === 'contact-page';
  const link = safeUrl(point.value);
  if (isPage && link) {
    return <a className="text-link" href={link} target="_blank" rel="noopener noreferrer">{shortAddress(link)}</a>;
  }
  return <span className={styles.value}>{point.value}</span>;
}

function ContactAction({ point, chosen, disabled, onUse }: {
  point: ContactPoint; chosen: boolean; disabled: boolean; onUse: (address: string) => void;
}) {
  if (point.kind !== 'email') return null;
  if (chosen) return <span className="muted">The pitch goes here</span>;
  return (
    <button type="button" className="text-button" disabled={disabled} aria-label={'Send to ' + point.value}
      onClick={() => onUse(point.value)}>
      Send to this address
    </button>
  );
}

function ContactRow({ point, chosen, disabled, onUse }: {
  point: ContactPoint; chosen: boolean; disabled: boolean; onUse: (address: string) => void;
}) {
  const source = safeUrl(point.page);
  return (
    <li>
      <div>
        <span className={styles.point}>
          <span className={prospects.kind}>{contactKindLabels[point.kind]}</span>
          <ContactValue point={point} />
          {point.role && <span className={mentions.owner} title={roleAddressHint}>{roleAddressLabel}</span>}
        </span>
        {point.label && <span className={mentions.route}>Shown as “{point.label}”</span>}
        {source && (
          <span className={mentions.route}>
            Found on <a href={source} target="_blank" rel="noopener noreferrer">{shortAddress(source)}</a>
          </span>
        )}
      </div>
      <ContactAction point={point} chosen={chosen} disabled={disabled} onUse={onUse} />
    </li>
  );
}

function WritingStatus({ pitch, writers }: { pitch: Pitch; writers: Writer[] }) {
  const writing = pitch.writing;
  if (!writing) return null;
  const line = writingLine(writing, writers);
  if (writing.state === 'failed') return <p className={content.blocking} role="alert">{line}</p>;
  if (writingUnderway(writing)) return <p className="muted" role="status">{line}</p>;
  const current = pitch.origin === 'pinler';
  if (!current) return null;
  return <p className="muted">{line}</p>;
}

function WriteForMe({ project, base, pitch, disabled }: {
  project: Project; base: string; pitch: Pitch; disabled: boolean;
}) {
  const client = useQueryClient();
  const writers = useWriters();
  const [choice, setChoice] = useState('');
  const write = useMutation({
    mutationFn: (writerId: string) => research<Pitch>(pitchPath(project, pitch.id) + '/write', 'POST', { writerId }),
    onSuccess: queued => keepPitch(client, project, queued),
  });
  if (writers.isPending) return null;
  const connected = writers.data?.filter(writer => writer.configured) ?? [];
  if (!connected.length) {
    return (
      <div className={styles.section}>
        <ErrorMessage error={writers.error} />
        <p className="muted">
          Pinler can also write it for you: <ProjectLink base={base} route="providers#writing-models">connect a writing
          model</ProjectLink> with your own key.
        </p>
      </div>
    );
  }
  const writer = connected.find(entry => entry.id === choice) ?? connected[0]!;
  let label = 'Write it for me';
  if (write.isPending) label = 'Asking…';
  return (
    <div className={styles.section}>
      <h4>Write it for me</h4>
      <p className="muted">
        Pinler writes the subject and message from the page as read and your product profile, with the model on your
        own key. It spends tokens on that account and replaces the current subject and message.
      </p>
      <WritingStatus pitch={pitch} writers={connected} />
      <form className={styles.inline} onSubmit={event => {
        event.preventDefault();
        write.mutate(writer.id);
      }}>
        <label>
          Writing model
          <select value={writer.id} onChange={event => setChoice(event.target.value)}>
            {connected.map(entry => <option key={entry.id} value={entry.id}>{entry.name}</option>)}
          </select>
        </label>
        <button className="quiet" disabled={disabled || write.isPending}>{label}</button>
      </form>
      <ErrorMessage error={write.error} />
    </div>
  );
}

function safeMailto(address: string | null) {
  if (!address) return null;
  if (!address.startsWith('mailto:')) return null;
  return address;
}

function Envelope({ handoff }: { handoff: PitchHandoff }) {
  return (
    <>
      <dl className={styles.envelope}>
        <dt>To</dt>
        <dd>{handoff.to ?? 'No address'}</dd>
        <dt>Subject</dt>
        <dd>{handoff.subject}</dd>
      </dl>
      <pre className={styles.text}>{handoff.text}</pre>
    </>
  );
}

function Handoff({ project, pitch, skipping, onSkip, onChanged }: {
  project: Project; pitch: Pitch; skipping: boolean; onSkip: () => void; onChanged: OnChanged;
}) {
  const handoff = useHandoff(project, pitch, true);
  return (
    <div className={styles.section}>
      <h4>Send it yourself</h4>
      <p className="muted">
        Approved {displayTime(pitch.approvedAt)}. Pinler never sends a pitch: open it in your mail app or copy it, send
        it, then mark it as sent.
      </p>
      <ErrorMessage error={handoff.error} />
      {handoff.isPending && <p role="status">Loading the approved text…</p>}
      {handoff.data && (
        <HandoffText project={project} pitch={pitch} handoff={handoff.data} skipping={skipping} onSkip={onSkip}
          onChanged={onChanged} />
      )}
    </div>
  );
}

function HandoffText({ project, pitch, handoff, skipping, onSkip, onChanged }: {
  project: Project; pitch: Pitch; handoff: PitchHandoff; skipping: boolean; onSkip: () => void; onChanged: OnChanged;
}) {
  const mailto = safeMailto(handoff.mailto);
  const [via, setVia] = useState<PitchSendRoute | null>(null);
  const line = handoffLine(handoff);
  let route: PitchSendRoute = 'copy';
  if (mailto) route = 'mail-app';
  if (via) route = via;
  return (
    <>
      <Envelope handoff={handoff} />
      {line && <p className="muted">{line}</p>}
      <div className={mentions.actions}>
        {mailto && (
          <a className="button-link primary" href={mailto} onClick={() => setVia('mail-app')}>Open in mail app</a>
        )}
        <CopyButton label="Copy text" text={copyText(handoff)} />
      </div>
      <SentForm project={project} pitch={pitch} handoff={handoff} route={route} onRoute={setVia} onChanged={onChanged} />
      {!skipping && (
        <div className={mentions.actions}>
          <button type="button" className="text-button" onClick={onSkip}>Skip it instead</button>
        </div>
      )}
    </>
  );
}

function SentForm({ project, pitch, handoff, route, onRoute, onChanged }: {
  project: Project; pitch: Pitch; handoff: PitchHandoff; route: PitchSendRoute; onRoute: (via: PitchSendRoute) => void;
  onChanged: OnChanged;
}) {
  const [note, setNote] = useState('');
  const sent = useMutation({
    mutationFn: () => research<Pitch>(pitchPath(project, pitch.id) + '/sent', 'POST', sentInput(handoff, route, note)),
    onSuccess: onChanged,
  });
  let label = 'Mark as sent';
  if (sent.isPending) label = 'Saving…';
  return (
    <>
      <form className={styles.inline} onSubmit={event => {
        event.preventDefault();
        sent.mutate();
      }}>
        <label>
          How you sent it
          <select value={route} onChange={event => onRoute(event.target.value as PitchSendRoute)}>
            {sendRoutes.map(item => <option key={item} value={item}>{sendRouteLabels[item]}</option>)}
          </select>
        </label>
        <label>
          Note (optional)
          <input value={note} maxLength={pitchLimits.note} placeholder="From my work address"
            onChange={event => setNote(event.target.value)} />
        </label>
        <button disabled={sent.isPending}>{label}</button>
      </form>
      <ErrorMessage error={sent.error} />
    </>
  );
}

function SkipPitch({ pending, onSkip, onCancel }: {
  pending: boolean; onSkip: (reason: string) => void; onCancel: () => void;
}) {
  const [reason, setReason] = useState('');
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const text = reason.trim();
    if (text) onSkip(text);
  }
  let label = 'Skip the pitch';
  if (pending) label = 'Skipping…';
  return (
    <form className={prospects.skip} onSubmit={submit}>
      <label>
        Why skip it
        <input value={reason} required maxLength={pitchLimits.skipReason} placeholder="They stopped updating the list"
          onChange={event => setReason(event.target.value)} autoFocus />
      </label>
      <div className={mentions.actions}>
        <button className="primary" disabled={pending}>{label}</button>
        <button type="button" className="quiet" onClick={onCancel}>Cancel</button>
      </div>
    </form>
  );
}

function sentLine(pitch: Pitch) {
  let line = 'Sent ' + displayTime(pitch.sentAt);
  if (pitch.sentVia) line += ', ' + sendRouteLabels[pitch.sentVia].toLowerCase();
  line += '.';
  if (pitch.sentNote) line += ' ' + pitch.sentNote;
  return line;
}

function SentPitch({ project, pitch, onChanged }: { project: Project; pitch: Pitch; onChanged: OnChanged }) {
  const handoff = useHandoff(project, pitch, true);
  return (
    <div className={styles.editor}>
      <p>{sentLine(pitch)}</p>
      <ErrorMessage error={handoff.error} />
      {handoff.isPending && <p role="status">Loading the text that went out…</p>}
      {handoff.data && <Envelope handoff={handoff.data} />}
      {pitch.threadId && <Thread project={project} threadId={pitch.threadId} onChanged={onChanged} />}
    </div>
  );
}

function threadPath(project: Project, threadId: string) {
  return projectPath(project) + '/outreach/' + threadId;
}

function threadKey(project: Project, threadId: string) {
  return ['outreach-thread', project.id, threadId];
}

function Thread({ project, threadId, onChanged }: { project: Project; threadId: string; onChanged: OnChanged }) {
  const thread = useQuery({
    queryKey: threadKey(project, threadId),
    queryFn: ({ signal }) => research<OutreachThreadDetail>(threadPath(project, threadId), 'GET', undefined, undefined,
      signal),
  });
  return (
    <section className={styles.section + ' ' + styles.thread}>
      <h4>Thread</h4>
      <ErrorMessage error={thread.error} />
      {thread.isPending && <p role="status">Loading the thread…</p>}
      {thread.data && <ThreadBody project={project} thread={thread.data} onChanged={onChanged} />}
    </section>
  );
}

function ThreadBody({ project, thread, onChanged }: {
  project: Project; thread: OutreachThreadDetail; onChanged: OnChanged;
}) {
  const current = settableState(thread.state);
  const waitsForYou = thread.state === 'needs-you' && thread.reasons.length > 0;
  const followUpDue = followUpDueFor(thread);
  const answerable = thread.state === 'replied';
  const answered = answerable || thread.state === 'needs-you';
  const placeable = thread.state === 'agreed' || thread.placementUrl !== null;
  return (
    <>
      <p>{threadLine(thread)}</p>
      {waitsForYou && (
        <ul>{thread.reasons.map(reason => <li key={reason.kind}>{reason.message}</li>)}</ul>
      )}
      {thread.replies.map(reply => <Reply key={reply.id} reply={reply} />)}
      {followUpDue && (
        <ThreadDraft project={project} threadId={thread.id} action="follow-up" label="Prepare the follow-up"
          onChanged={onChanged} />
      )}
      {answerable && (
        <ThreadDraft project={project} threadId={thread.id} action="reply-draft" label="Draft an answer"
          onChanged={onChanged} />
      )}
      {answered && <RedirectThread project={project} threadId={thread.id} onChanged={onChanged} />}
      {current && <ThreadStateForm key={thread.revision} project={project} thread={thread} current={current} />}
      {thread.placementUrl && (
        <p>
          The mention goes on{' '}
          <a href={thread.placementUrl} target="_blank" rel="noopener noreferrer">{thread.placementUrl}</a>.
        </p>
      )}
      {thread.placementProblem && <p>{thread.placementProblem}</p>}
      {thread.placementUrl && <CheckPlacement project={project} threadId={thread.id} />}
      {placeable && <PlacementForm key={'placement-' + thread.revision} project={project} thread={thread} />}
      <PasteReply project={project} threadId={thread.id} />
    </>
  );
}

function Reply({ reply }: { reply: OutreachReply }) {
  return (
    <figure className={styles.reply}>
      <figcaption>Their reply, received {displayTime(reply.receivedAt)}</figcaption>
      <pre className={styles.text}>{reply.text}</pre>
    </figure>
  );
}

// Both open a pitch draft in the thread, or return the one already open, which the list then shows under Drafts.
function ThreadDraft({ project, threadId, action, label, onChanged }: {
  project: Project; threadId: string; action: 'follow-up' | 'reply-draft'; label: string; onChanged: OnChanged;
}) {
  const prepared = useMutation({
    mutationFn: () => research<Pitch>(threadPath(project, threadId) + '/' + action, 'POST'),
    onSuccess: onChanged,
  });
  let text = label;
  if (prepared.isPending) text = 'Preparing…';
  return (
    <div>
      <button type="button" disabled={prepared.isPending} onClick={() => prepared.mutate()}>{text}</button>
      <ErrorMessage error={prepared.error} />
    </div>
  );
}

function CheckPlacement({ project, threadId }: { project: Project; threadId: string }) {
  const client = useQueryClient();
  const checked = useMutation({
    mutationFn: () => research<OutreachThreadDetail>(threadPath(project, threadId) + '/check', 'POST'),
    onSuccess: detail => {
      client.setQueryData(threadKey(project, threadId), detail);
      return client.invalidateQueries({ queryKey: threadsKey(project) });
    },
  });
  let label = 'Check the page';
  if (checked.isPending) label = 'Checking…';
  return (
    <div>
      <button type="button" disabled={checked.isPending} onClick={() => checked.mutate()}>{label}</button>
      <ErrorMessage error={checked.error} />
    </div>
  );
}

function RedirectThread({ project, threadId, onChanged }: {
  project: Project; threadId: string; onChanged: OnChanged;
}) {
  const [recipient, setRecipient] = useState('');
  const redirected = useMutation({
    mutationFn: () => research<Pitch>(threadPath(project, threadId) + '/redirect', 'POST', { recipient }),
    onSuccess: onChanged,
  });
  const empty = !recipient.trim();
  let label = 'Open a pitch to this address';
  if (redirected.isPending) label = 'Opening…';
  return (
    <>
      <form className={styles.inline} onSubmit={event => {
        event.preventDefault();
        redirected.mutate();
      }}>
        <label>
          They gave another address
          <input type="email" value={recipient} placeholder="editor@example.org"
            onChange={event => setRecipient(event.target.value)} />
        </label>
        <button disabled={redirected.isPending || empty}>{label}</button>
      </form>
      <ErrorMessage error={redirected.error} />
    </>
  );
}

function ThreadStateForm({ project, thread, current }: {
  project: Project; thread: OutreachThreadDetail; current: SettableThreadState;
}) {
  const client = useQueryClient();
  const [state, setState] = useState<SettableThreadState>(current);
  const saved = useMutation({
    mutationFn: () => research<OutreachThreadDetail>(threadPath(project, thread.id), 'PATCH',
      { revision: thread.revision, state }),
    onSuccess: detail => {
      client.setQueryData(threadKey(project, thread.id), detail);
      return client.invalidateQueries({ queryKey: threadsKey(project) });
    },
  });
  const unchanged = state === current;
  let label = 'Save the state';
  if (saved.isPending) label = 'Saving…';
  return (
    <>
      <form className={styles.inline} onSubmit={event => {
        event.preventDefault();
        saved.mutate();
      }}>
        <label>
          State
          <select value={state} onChange={event => setState(event.target.value as SettableThreadState)}>
            {settableThreadStates.map(item => <option key={item} value={item}>{threadStateLabels[item]}</option>)}
          </select>
        </label>
        <button disabled={saved.isPending || unchanged}>{label}</button>
      </form>
      <ErrorMessage error={saved.error} />
    </>
  );
}

function PlacementForm({ project, thread }: { project: Project; thread: OutreachThreadDetail }) {
  const client = useQueryClient();
  const [address, setAddress] = useState(thread.placementUrl ?? '');
  const saved = useMutation({
    mutationFn: () => research<OutreachThreadDetail>(threadPath(project, thread.id), 'PATCH',
      { revision: thread.revision, placementUrl: placementValue(address) }),
    onSuccess: detail => client.setQueryData(threadKey(project, thread.id), detail),
  });
  const unchanged = placementValue(address) === thread.placementUrl;
  let label = 'Save the page';
  if (saved.isPending) label = 'Saving…';
  return (
    <>
      <form className={styles.inline} onSubmit={event => {
        event.preventDefault();
        saved.mutate();
      }}>
        <label>
          Page with the mention
          <input type="url" value={address} maxLength={2048} placeholder="https://example.org/best-apps"
            onChange={event => setAddress(event.target.value)} />
        </label>
        <button disabled={saved.isPending || unchanged}>{label}</button>
      </form>
      <ErrorMessage error={saved.error} />
    </>
  );
}

function PasteReply({ project, threadId }: { project: Project; threadId: string }) {
  const client = useQueryClient();
  const [text, setText] = useState('');
  const saved = useMutation({
    mutationFn: () => research<OutreachThreadDetail>(threadPath(project, threadId) + '/replies', 'POST', { text }),
    onSuccess: detail => {
      client.setQueryData(threadKey(project, threadId), detail);
      setText('');
      return client.invalidateQueries({ queryKey: threadsKey(project) });
    },
  });
  const empty = !text.trim();
  let label = 'Add their reply';
  if (saved.isPending) label = 'Saving…';
  return (
    <form className={styles.fields} onSubmit={event => {
      event.preventDefault();
      saved.mutate();
    }}>
      <label>
        Paste their reply
        <textarea value={text} rows={5} maxLength={replyMaxLength} onChange={event => setText(event.target.value)} />
      </label>
      <div>
        <button disabled={saved.isPending || empty}>{label}</button>
      </div>
      <ErrorMessage error={saved.error} />
    </form>
  );
}

// A skipped pitch keeps the draft that was set aside, so it can be reused in a new pitch.
function SkippedPitch({ pitch }: { pitch: Pitch }) {
  const draft = [pitch.subject, pitch.body].filter(Boolean).join('\n\n');
  return (
    <div className={styles.editor}>
      <p>Skipped: {pitch.skipReason}</p>
      {draft && <pre className={styles.text}>{draft}</pre>}
    </div>
  );
}

function Sender({ project }: { project: Project }) {
  const settings = useQuery({
    queryKey: ['outreach-sender', project.id],
    queryFn: ({ signal }) => research<OutreachSenderSettings>(projectPath(project) + '/outreach/sender', 'GET',
      undefined, undefined, signal),
  });
  return (
    <div className={prospects.inner}>
      <ErrorMessage error={settings.error} />
      {settings.isPending && <p role="status">Loading the sender…</p>}
      {settings.data && <SenderForm project={project} initial={senderFields(settings.data)} />}
    </div>
  );
}

function followUpSettingsPath(project: Project) {
  return projectPath(project) + '/outreach/follow-up-settings';
}

function FollowUps({ project }: { project: Project }) {
  const settings = useQuery({
    queryKey: ['outreach-follow-ups', project.id],
    queryFn: ({ signal }) => research<FollowUpSettings>(followUpSettingsPath(project), 'GET', undefined, undefined,
      signal),
  });
  return (
    <div className={prospects.inner}>
      <ErrorMessage error={settings.error} />
      {settings.isPending && <p role="status">Loading the follow-up settings…</p>}
      {settings.data && <FollowUpForm project={project} initial={settings.data} />}
    </div>
  );
}

function FollowUpForm({ project, initial }: { project: Project; initial: FollowUpSettings }) {
  const client = useQueryClient();
  const [days, setDays] = useState(String(initial.days));
  const [limit, setLimit] = useState(String(initial.limit));
  const save = useMutation({
    mutationFn: () => research<FollowUpSettings>(followUpSettingsPath(project), 'PUT',
      { days: Number(days), limit: Number(limit) }),
    onSuccess: saved => {
      client.setQueryData(['outreach-follow-ups', project.id], saved);
      void client.invalidateQueries({ queryKey: threadsKey(project) });
      return client.invalidateQueries({ queryKey: ['outreach-thread', project.id] });
    },
  });
  function changeDays(value: string) {
    setDays(value);
    save.reset();
  }
  function changeLimit(value: string) {
    setLimit(value);
    save.reset();
  }
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    save.mutate();
  }
  let label = 'Save the follow-ups';
  if (save.isPending) label = 'Saving…';
  return (
    <form className={mentions.form} onSubmit={submit}>
      <div className={mentions.fields}>
        <label>
          Days without an answer
          <input type="number" required min={followUpLimits.minDays} max={followUpLimits.maxDays} value={days}
            onChange={event => changeDays(event.target.value)} />
        </label>
        <label>
          Follow-ups per thread
          <input type="number" required min={0} max={followUpLimits.maxFollowUps} value={limit}
            onChange={event => changeLimit(event.target.value)} />
        </label>
      </div>
      <p className="muted">
        A thread still waiting for an answer gets a follow-up once this many days passed since your last message. 0
        follow-ups turns them off.
      </p>
      {save.data && <p className="notice" role="status">Saved. {followUpSettingsLine(save.data)}</p>}
      <ErrorMessage error={save.error} />
      <div className={mentions.actions}>
        <button className="primary" disabled={save.isPending}>{label}</button>
      </div>
    </form>
  );
}

function SenderForm({ project, initial }: { project: Project; initial: SenderFields }) {
  const client = useQueryClient();
  const [fields, setFields] = useState<SenderFields>(initial);
  const save = useMutation({
    mutationFn: () => research<OutreachSenderSaved>(projectPath(project) + '/outreach/sender', 'PUT',
      senderInput(fields)),
    onSuccess: saved => {
      client.setQueryData(['outreach-sender', project.id], { sender: saved.sender, defaultOptOut: saved.defaultOptOut });
      void client.invalidateQueries({ queryKey: ['pitch', project.id] });
      return invalidatePitches(client, project);
    },
  });
  function change(name: keyof SenderFields, value: string) {
    setFields({ ...fields, [name]: value });
    save.reset();
  }
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    save.mutate();
  }
  let label = 'Save the sender';
  if (save.isPending) label = 'Saving…';
  return (
    <form className={mentions.form} onSubmit={submit}>
      <div className={mentions.fields}>
        <label>
          Your name
          <input value={fields.name} required maxLength={pitchLimits.senderName} placeholder="Marie Laurent"
            onChange={event => change('name', event.target.value)} />
        </label>
        <label>
          Company (optional)
          <input value={fields.company} maxLength={pitchLimits.company} placeholder="Slotwise"
            onChange={event => change('company', event.target.value)} />
        </label>
      </div>
      <label className={prospects.field}>
        Postal address (optional)
        <input value={fields.postalAddress} maxLength={pitchLimits.postalAddress}
          placeholder="1 Example Street, Springfield" onChange={event => change('postalAddress', event.target.value)} />
      </label>
      <label className={prospects.field}>
        Opt-out line (optional)
        <textarea rows={3} value={fields.optOut} maxLength={pitchLimits.optOut}
          onChange={event => change('optOut', event.target.value)} />
      </label>
      <p className="muted">
        These lines end every pitch. Some laws on commercial e-mail ask for a postal address and a way to stop hearing
        from you. Saving puts the new footer on every open pitch, which then needs approving again.
      </p>
      {save.data && <p className="notice" role="status">{senderSavedLine(save.data.pitchesUpdated)}</p>}
      <ErrorMessage error={save.error} />
      <div className={mentions.actions}>
        <button className="primary" disabled={save.isPending}>{label}</button>
      </div>
    </form>
  );
}
