'use client';
import { useState, type FormEvent } from 'react';
import { keepPreviousData, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ApiError, research } from '../lib/client';
import { downloadFile } from '../lib/export';
import { pageRange } from '../lib/mentions';
import { displayTime, type Project } from '../lib/models';
import {
  bodyWords, changedQuote, emptyQuote, fieldsOf, formatOf, kindOf, pressApproveHint, pressChanges, pressFile, pressFormats,
  pressKinds, pressLimits, pressName, pressStateLabels, pressStates, type PressChanges, type PressFields, type PressFormat,
  type PressQuote, type PressRelease, type PressReleaseExport, type PressReleaseList, type PressState,
} from '../lib/press-releases';
import { Checks } from './content-articles';
import { CopyButton, Empty, ErrorMessage } from './shared';
import mentions from './mentions.module.css';
import pitches from './pitches.module.css';
import prospects from './prospects.module.css';
import styles from './press-releases.module.css';

type Props = { project: Project };
type OnChanged = (release: PressRelease) => void;
const pageSize = 20;

function releasesPath(project: Project) {
  return 'projects/' + encodeURIComponent(project.id) + '/press-releases';
}

function stateClass(state: PressState) {
  if (state === 'approved') return prospects.shortlisted;
  return mentions.owner;
}

export function PressReleases({ project }: Props) {
  const client = useQueryClient();
  const [state, setState] = useState<PressState>('draft');
  const [offset, setOffset] = useState(0);
  const [openId, setOpenId] = useState<string | null>(null);
  const [moved, setMoved] = useState<string | null>(null);
  const list = useQuery({
    queryKey: ['press-releases', project.id, state, offset],
    queryFn: ({ signal }) => research<PressReleaseList>(releasesPath(project) + '?state=' + state + '&limit=' + pageSize
      + '&offset=' + offset, 'GET', undefined, undefined, signal),
    placeholderData: keepPreviousData,
  });
  function show(next: PressState) {
    setState(next);
    setOffset(0);
  }
  // A release stays in view under its new state; an archived one leaves the list with a line.
  function follow(release: PressRelease) {
    setMoved(null);
    if (release.state === 'archived') {
      setOpenId(null);
      setMoved(pressName(release) + ' is archived. Show archived releases to bring it back.');
    } else {
      setOpenId(release.id);
      if (release.state !== state) show(release.state);
    }
    return client.invalidateQueries({ queryKey: ['press-releases', project.id] });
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
  const shown = data?.releases.length ?? 0;
  const known = !!data && pressStates.some(item => data.counts[item] > 0);
  const hasMore = !!data && data.offset + shown < data.total;
  const showPager = offset > 0 || hasMore;
  const listed = !!data && shown > 0;
  const noReleases = !!data && !known;
  const noneInState = known && !shown;
  return (
    <section className="panel" aria-labelledby="press-title">
      <div className="panel-title">
        <h2 id="press-title">Press releases</h2>
        {listed && <span className="counter">{pageRange(data, shown)}</span>}
      </div>
      <p className={mentions.intro}>
        Write an announcement with everything an editor expects: a headline, a date line, quotes with their speakers and a
        press contact. You approve the exact text, then copy it wherever you send it. Pinler sends nothing.
      </p>
      <NewRelease project={project} onCreated={follow} />
      {known && (
        <div className={'form-row ' + mentions.filters + ' ' + prospects.filters}>
          <label>
            Show
            <select value={state} onChange={event => {
              show(event.target.value as PressState);
              setOpenId(null);
              setMoved(null);
            }}>
              {pressStates.map(item => (
                <option key={item} value={item}>{pressStateLabels[item]} ({data.counts[item]})</option>
              ))}
            </select>
          </label>
        </div>
      )}
      {moved && <p className="notice" role="status">{moved}</p>}
      <ErrorMessage error={list.error} />
      {list.isPending && <p role="status">Loading press releases…</p>}
      {noReleases && (
        <Empty title="No press releases yet">
          <p>Choose what you announce and start one above.</p>
        </Empty>
      )}
      {noneInState && <p className="muted">No {pressStateLabels[state].toLowerCase()} releases.</p>}
      {listed && (
        <ul className={mentions.pages}>
          {data.releases.map(release => (
            <ReleaseRow key={release.id} project={project} release={release} open={openId === release.id}
              onToggle={() => toggle(release.id)} onChanged={follow} />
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

function NewRelease({ project, onCreated }: { project: Project; onCreated: OnChanged }) {
  const create = useMutation({
    mutationFn: (kind: string) => research<PressRelease>(releasesPath(project), 'POST', { kind }),
    onSuccess: onCreated,
  });
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    create.mutate(String(form.get('kind')));
  }
  let label = 'Start a release';
  if (create.isPending) label = 'Starting…';
  return (
    <div className={pitches.new}>
      <form className={pitches.inline} onSubmit={submit}>
        <label>
          What do you announce?
          <select name="kind" defaultValue="launch">
            {pressKinds.map(([kind, name]) => <option key={kind} value={kind}>{name}</option>)}
          </select>
        </label>
        <button className="primary" disabled={create.isPending}>{label}</button>
      </form>
      <ErrorMessage error={create.error} />
    </div>
  );
}

function ReleaseRow({ project, release, open, onToggle, onChanged }: {
  project: Project; release: PressRelease; open: boolean; onToggle: () => void; onChanged: OnChanged;
}) {
  const name = pressName(release);
  const kind = pressKinds.find(([value]) => value === release.kind)?.[1];
  let toggleLabel = 'Open';
  if (open) toggleLabel = 'Close';
  return (
    <li className={mentions.page}>
      <div className={mentions.pageHead}>
        <span className="row-title">{name}</span>
        <span className={stateClass(release.state)}>{pressStateLabels[release.state]}</span>
      </div>
      <div className={mentions.reading}>
        <p className={mentions.meta}>{kind} · Changed {displayTime(release.updatedAt)}</p>
        <div className={mentions.actions}>
          <button type="button" className="text-button" aria-expanded={open} onClick={onToggle}
            aria-label={toggleLabel + ' ' + name}>
            {toggleLabel}
          </button>
        </div>
      </div>
      {open && <ReleaseEditor project={project} releaseId={release.id} onChanged={onChanged} />}
    </li>
  );
}

function ReleaseEditor({ project, releaseId, onChanged }: { project: Project; releaseId: string; onChanged: OnChanged }) {
  const client = useQueryClient();
  const [stale, setStale] = useState(false);
  const key = ['press-release', project.id, releaseId];
  const detail = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => research<PressRelease>(releasesPath(project) + '/' + releaseId, 'GET', undefined, undefined, signal),
  });
  const release = detail.data;
  if (detail.isPending) return <p role="status">Loading the release…</p>;
  if (!release) return <ErrorMessage error={detail.error} />;
  function changed(saved: PressRelease) {
    client.setQueryData(key, saved);
    setStale(false);
    return onChanged(saved);
  }
  function reread() {
    setStale(true);
    void detail.refetch();
  }
  if (release.state === 'archived') return <ArchivedRelease project={project} release={release} onChanged={changed} />;
  // A new revision is a new text to read, so the fields start again from it.
  return (
    <div className={pitches.editor}>
      <ReleaseDraft key={release.revision} project={project} release={release} stale={stale} onStale={reread} onChanged={changed} />
    </div>
  );
}

function ArchivedRelease({ project, release, onChanged }: { project: Project; release: PressRelease; onChanged: OnChanged }) {
  const restore = useMutation({
    mutationFn: () => research<PressRelease>(releasesPath(project) + '/' + release.id + '/restore', 'POST', {}),
    onSuccess: onChanged,
  });
  return (
    <div className={pitches.editor}>
      <p className="muted">This release is archived. Restore it to change or approve it.</p>
      <div className={mentions.actions}>
        <button className="quiet" disabled={restore.isPending} onClick={() => restore.mutate()}>Restore</button>
      </div>
      <ErrorMessage error={restore.error} />
      <ReleaseText project={project} release={release} />
    </div>
  );
}

function ReleaseDraft({ project, release, stale, onStale, onChanged }: {
  project: Project; release: PressRelease; stale: boolean; onStale: () => void; onChanged: OnChanged;
}) {
  const [fields, setFields] = useState<PressFields>(fieldsOf(release));
  const path = releasesPath(project) + '/' + release.id;
  const changes = pressChanges(release, fields);
  const unsaved = Object.keys(changes).length > 0;
  const save = useMutation({
    mutationFn: (change: PressChanges) => research<PressRelease>(path, 'PATCH', { revision: release.revision, ...change }),
    onSuccess: onChanged,
    onError: failure => {
      const conflict = failure instanceof ApiError && failure.status === 409;
      if (conflict) onStale();
    },
  });
  const approve = useMutation({
    mutationFn: () => research<PressRelease>(path + '/approve', 'POST', { contentHash: release.contentHash }),
    onSuccess: onChanged,
  });
  const archive = useMutation({
    mutationFn: () => research<PressRelease>(path + '/archive', 'POST', {}),
    onSuccess: onChanged,
  });
  function change(changed: Partial<PressFields>) {
    setFields({ ...fields, ...changed });
  }
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (unsaved) save.mutate(changes);
  }
  const busy = save.isPending || approve.isPending || archive.isPending;
  const hint = pressApproveHint(release, unsaved);
  const blocked = release.checks.some(check => check.severity === 'blocking');
  const dropsApproval = release.approved && unsaved;
  let saveLabel = 'Save the release';
  if (save.isPending) saveLabel = 'Saving…';
  let approveLabel = 'Approve the release';
  if (approve.isPending) approveLabel = 'Approving…';
  return (
    <>
      <form className={pitches.section} onSubmit={submit}>
        <h4>The announcement</h4>
        <div className="form-row">
          <label>
            What you announce
            <select value={fields.kind} onChange={event => change({ kind: kindOf(event.target.value) })}>
              {pressKinds.map(([kind, name]) => <option key={kind} value={kind}>{name}</option>)}
            </select>
          </label>
          <label>
            City
            <input value={fields.city} maxLength={pressLimits.city} placeholder="Lyon" onChange={event => change({ city: event.target.value })} />
          </label>
          <label>
            Release date
            <input type="date" value={fields.releaseDate} onChange={event => change({ releaseDate: event.target.value })} />
          </label>
        </div>
        <label className={prospects.field}>
          <span className={mentions.label}>
            Headline
            <span className={mentions.count}>{fields.headline.length} of {pressLimits.headline}</span>
          </span>
          <input value={fields.headline} maxLength={pressLimits.headline} placeholder="Pg Bridge 2.0 reads replicas"
            onChange={event => change({ headline: event.target.value })} />
        </label>
        <label className={prospects.field}>
          <span>Subheading <span className="optional">optional</span></span>
          <input value={fields.subheading} maxLength={pressLimits.subheading}
            onChange={event => change({ subheading: event.target.value })} />
        </label>
        <label className={prospects.field}>
          <span className={mentions.label}>
            Text
            <span className={mentions.count}>{bodyWords(fields.body)}</span>
          </span>
          <textarea rows={12} value={fields.body} maxLength={pressLimits.body}
            placeholder={'Say what happened, who it is for and why it matters.\n\nLeave a blank line between paragraphs.'}
            onChange={event => change({ body: event.target.value })} />
        </label>
        <Quotes quotes={fields.quotes} onChange={quotes => change({ quotes })} />
        <label className={prospects.field}>
          About the product or company
          <textarea rows={4} value={fields.about} maxLength={pressLimits.about} onChange={event => change({ about: event.target.value })} />
        </label>
        <div className="form-row">
          <label>
            Press contact
            <input value={fields.contactName} maxLength={pressLimits.contactName} placeholder="Marie Laurent"
              onChange={event => change({ contactName: event.target.value })} />
          </label>
          <label>
            Contact e-mail
            <input type="email" value={fields.contactEmail} placeholder="press@example.com"
              onChange={event => change({ contactEmail: event.target.value })} />
          </label>
        </div>
        <label className={prospects.field}>
          <span>Pages that confirm the news <span className="optional">one per line, not part of the text</span></span>
          <textarea rows={2} value={fields.evidence} placeholder="https://example.com/changelog"
            onChange={event => change({ evidence: event.target.value })} />
        </label>
        {stale && (
          <p className="notice" role="status">
            Someone changed this release since you opened it. It shows the latest version now: make your edits again.
          </p>
        )}
        {!stale && <ErrorMessage error={save.error} />}
        <div className={mentions.actions}>
          <button className="quiet" disabled={!unsaved || busy}>{saveLabel}</button>
          {dropsApproval && <span className="muted">Saving a change drops the approval.</span>}
        </div>
      </form>
      <div className={pitches.section}>
        <h4>Checks</h4>
        <Checks checks={release.checks} />
        {unsaved && <p className="muted">Save to check your edits.</p>}
      </div>
      <ReleaseText project={project} release={release} />
      <div className={pitches.section}>
        <div className={mentions.actions}>
          {!release.approved && (
            <button className="primary" disabled={unsaved || blocked || busy} onClick={() => approve.mutate()}>{approveLabel}</button>
          )}
          <button type="button" className="text-button" disabled={busy || unsaved} onClick={() => archive.mutate()}>Archive</button>
        </div>
        {!release.approved && hint && <p className="muted">{hint}</p>}
        <ErrorMessage error={approve.error ?? archive.error} />
      </div>
    </>
  );
}

function Quotes({ quotes, onChange }: { quotes: PressQuote[]; onChange: (quotes: PressQuote[]) => void }) {
  function edit(index: number, change: Partial<PressQuote>) {
    onChange(quotes.map((quote, at) => {
      if (at !== index) return quote;
      return changedQuote(quote, change);
    }));
  }
  const full = quotes.length >= pressLimits.quotes;
  return (
    <div className={styles.quotes}>
      <h5>Quotes</h5>
      {quotes.map((quote, index) => (
        <fieldset key={index} className={styles.quote}>
          <legend>Quote {index + 1}</legend>
          <label className={prospects.field}>
            Their words
            <textarea rows={3} value={quote.text} maxLength={pressLimits.quoteText} onChange={event => edit(index, { text: event.target.value })} />
          </label>
          <div className="form-row">
            <label>
              Speaker
              <input value={quote.speaker} maxLength={pressLimits.speaker} placeholder="Dana Ortiz"
                onChange={event => edit(index, { speaker: event.target.value })} />
            </label>
            <label>
              Role
              <input value={quote.role} maxLength={pressLimits.role} placeholder="CTO, Example Salons"
                onChange={event => edit(index, { role: event.target.value })} />
            </label>
          </div>
          <label className="check">
            <input type="checkbox" checked={quote.confirmed} onChange={event => edit(index, { confirmed: event.target.checked })} />
            The speaker agreed to be quoted with these words
          </label>
          <div>
            <button type="button" className="text-button" onClick={() => onChange(quotes.filter((_, at) => at !== index))}>
              Remove quote {index + 1}
            </button>
          </div>
        </fieldset>
      ))}
      {!full && (
        <div>
          <button type="button" onClick={() => onChange([...quotes, emptyQuote])}>Add a quote</button>
        </div>
      )}
    </div>
  );
}

function ReleaseText({ project, release }: { project: Project; release: PressRelease }) {
  const [format, setFormat] = useState<PressFormat>('text');
  const text = useQuery({
    queryKey: ['press-release-export', project.id, release.id, release.contentHash, format],
    queryFn: ({ signal }) => research<PressReleaseExport>(releasesPath(project) + '/' + release.id + '/export?format=' + format,
      'GET', undefined, undefined, signal),
    placeholderData: keepPreviousData,
  });
  const exported = text.data;
  function download(content: string) {
    const file = pressFile(release, format);
    downloadFile(file.name, content, file.mediaType);
  }
  let status = 'This is a draft. Approve it before you send it to anyone.';
  if (release.approved) status = 'You approved this text. Copy it to send it.';
  return (
    <div className={pitches.section}>
      <h4>The release as it reads</h4>
      <p className="muted">{status}</p>
      <div className={pitches.inline}>
        <label className={styles.format}>
          Format
          <select value={format} onChange={event => setFormat(formatOf(event.target.value))}>
            {pressFormats.map(([value, name]) => <option key={value} value={value}>{name}</option>)}
          </select>
        </label>
        {exported && !text.isPlaceholderData && (
          <div className={styles.copy}>
            <CopyButton key={exported.contentHash + exported.format} label="Copy" text={exported.content} />
            <button type="button" className="text-button" onClick={() => download(exported.content)}>Download</button>
          </div>
        )}
      </div>
      <ErrorMessage error={text.error} />
      {text.isPending && <p role="status">Reading the release…</p>}
      {exported && <pre className={styles.text}>{exported.content}</pre>}
    </div>
  );
}
