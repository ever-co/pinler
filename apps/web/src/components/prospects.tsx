'use client';
import { useState, type FormEvent } from 'react';
import Link from 'next/link';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ApiError, research } from '../lib/client';
import { linesOf, pageRange, readingLines } from '../lib/mentions';
import { displayTime, type Project } from '../lib/models';
import {
  importLine, languageLine, languageList, languageProblem, movedLine, prospectLimits, prospectName, prospectStates,
  prospectsQuery, reasonKinds, reasonLabels, refreshLine, stateLabels, targetingKinds,
  type BlockedDomains, type OutreachTargeting, type Prospect, type ProspectImport, type ProspectList,
  type ProspectReading, type ProspectReasonKind, type ProspectRefresh, type ProspectState,
} from '../lib/prospects';
import { Empty, ErrorMessage } from './shared';
import mentions from './mentions.module.css';
import styles from './prospects.module.css';

type Props = { project: Project; base: string };
const pageSize = 20;

function projectPath(project: Project) {
  return 'projects/' + encodeURIComponent(project.id);
}

function countOf(count: number, one: string, many: string) {
  if (count === 1) return count + ' ' + one;
  return count + ' ' + many;
}

function prospectReadingLines(reading: ProspectReading, address: string) {
  const lines = readingLines(reading, address);
  const language = languageLine(reading);
  if (language) lines.push(language);
  return lines;
}

function invalidateProspects(client: ReturnType<typeof useQueryClient>, project: Project) {
  return client.invalidateQueries({ queryKey: ['prospects', project.id] });
}

export function Prospects({ project, base }: Props) {
  const client = useQueryClient();
  const [state, setState] = useState<ProspectState>('open');
  const [reason, setReason] = useState<'' | ProspectReasonKind>('');
  const [offset, setOffset] = useState(0);
  const [moved, setMoved] = useState<string | null>(null);
  const list = useQuery({
    queryKey: ['prospects', project.id, state, reason, offset],
    queryFn: ({ signal }) => research<ProspectList>(projectPath(project) + '/prospects?'
      + prospectsQuery(state, reason, pageSize, offset), 'GET', undefined, undefined, signal),
  });
  const refresh = useMutation({
    mutationFn: () => research<ProspectRefresh>(projectPath(project) + '/prospects/refresh', 'POST', {}),
    onMutate: () => setMoved(null),
    onSuccess: () => invalidateProspects(client, project),
  });
  const data = list.data;
  const shown = data?.prospects.length ?? 0;
  const known = !!data && data.counts.open + data.counts.shortlisted + data.counts.skipped > 0;
  const hasMore = !!data && data.offset + shown < data.total;
  let findLabel = 'Find prospects';
  if (refresh.isPending) findLabel = 'Looking…';
  return (
    <section className="panel" aria-labelledby="prospects-title">
      <div className="panel-title">
        <h2 id="prospects-title">Prospects</h2>
        {data && shown > 0 && <span className="counter">{pageRange(data, shown)}</span>}
      </div>
      <p className={mentions.intro}>
        Pages and sites worth asking to mention you: other sites answers cite, pages that name competitors and not you,
        sites that link to a competitor and not to you, and ranked lists you are missing from. Finding them costs
        nothing: Pinler looks through what the project already holds.
      </p>
      <div className={mentions.actions}>
        <button type="button" className="primary" disabled={refresh.isPending} onClick={() => refresh.mutate()}>
          {findLabel}
        </button>
      </div>
      {refresh.data && <p className="notice" role="status">{refreshLine(refresh.data)}</p>}
      <ErrorMessage error={refresh.error} />
      {known && (
        <div className={'form-row ' + mentions.filters + ' ' + styles.filters}>
          <label>
            Show
            <select value={state} onChange={event => {
              setState(event.target.value as ProspectState);
              setOffset(0);
              setMoved(null);
            }}>
              {prospectStates.map(item => (
                <option key={item} value={item}>{stateLabels[item]} ({data.counts[item]})</option>
              ))}
            </select>
          </label>
          <label>
            Found because
            <select value={reason}
              onChange={event => {
                setReason(event.target.value as '' | ProspectReasonKind);
                setOffset(0);
                setMoved(null);
              }}>
              <option value="">Any reason</option>
              {reasonKinds.map(item => <option key={item} value={item}>{reasonLabels[item]}</option>)}
            </select>
          </label>
        </div>
      )}
      {moved && <p className="notice" role="status">{moved}</p>}
      <ErrorMessage error={list.error} />
      {list.isPending && <p role="status">Loading prospects…</p>}
      {data && !known && (
        <Empty title="No prospects yet">
          <p>
            Find prospects once answers cite other sites, or after a link gap or search result run. You can also import
            addresses you already have below.
          </p>
        </Empty>
      )}
      {data && known && !shown && <p className="muted">No {stateLabels[state].toLowerCase()} prospects match.</p>}
      {data && shown > 0 && (
        <ul className={mentions.pages}>
          {data.prospects.map(item => (
            <ProspectRow key={item.id} project={project} base={base} prospect={item} onMoved={line => {
              setMoved(line);
              refresh.reset();
            }} />
          ))}
        </ul>
      )}
      {data && (offset > 0 || hasMore) && (
        <div className="pager">
          <button className="quiet" disabled={offset === 0} onClick={() => setOffset(Math.max(0, offset - pageSize))}>
            Previous
          </button>
          <button className="quiet" disabled={!hasMore} onClick={() => setOffset(offset + pageSize)}>Next</button>
        </div>
      )}
      <details className={styles.more}>
        <summary>Import addresses</summary>
        <ImportForm project={project} />
      </details>
      <details className={styles.more}>
        <summary>Targeting</summary>
        <Targeting project={project} />
      </details>
    </section>
  );
}

function ProspectRow({ project, base, prospect, onMoved }: {
  project: Project; base: string; prospect: Prospect; onMoved: (line: string) => void;
}) {
  const client = useQueryClient();
  const [skipping, setSkipping] = useState(false);
  const path = projectPath(project) + '/prospects/' + prospect.id;
  const read = useMutation({
    mutationFn: () => research<Prospect>(path + '/check', 'POST', {}),
    onSuccess: () => invalidateProspects(client, project),
  });
  const update = useMutation({
    mutationFn: (change: { state: ProspectState; skipReason?: string }) => research<Prospect>(path, 'PATCH', change),
    onSuccess: saved => {
      setSkipping(false);
      onMoved(movedLine(saved));
      return invalidateProspects(client, project);
    },
  });
  const busy = read.isPending || update.isPending;
  let readLabel = 'Read the page';
  if (prospect.site) readLabel = 'Read the site';
  if (prospect.reading) readLabel = 'Read again';
  if (read.isPending) readLabel = 'Reading…';
  const open = prospect.state === 'open';
  return (
    <li className={mentions.page}>
      <div className={mentions.pageHead}>
        <a className="row-title" href={prospect.address} target="_blank" rel="noopener noreferrer"
          title={prospect.address}>
          {prospectName(prospect)}
        </a>
        {prospect.site && <span className={mentions.owner}>Whole site</span>}
        {prospect.state === 'shortlisted' && <span className={styles.shortlisted}>Shortlisted</span>}
      </div>
      <ul className={styles.reasons} aria-label="Why it is a prospect">
        {prospect.reasons.map(item => (
          <li key={item.kind + item.detail + (item.runId ?? '')}>
            <span className={styles.kind}>{reasonLabels[item.kind]}</span>
            <span>{item.detail}</span>
            {item.runId && <Link className="text-link" href={base + '/runs/' + item.runId}>Evidence</Link>}
          </li>
        ))}
      </ul>
      {prospect.state === 'skipped' && <p className={mentions.meta}>Skipped: {prospect.skipReason}</p>}
      <div className={mentions.reading}>
        {prospect.reading && (
          <div>
            {prospectReadingLines(prospect.reading, prospect.address).map(line => <p key={line}>{line}</p>)}
            <p className="muted">Read {displayTime(prospect.reading.checkedAt)}</p>
          </div>
        )}
        {!skipping && (
          <div className={mentions.actions}>
            <button type="button" className="quiet" disabled={busy} onClick={() => read.mutate()}>{readLabel}</button>
            {open && (
              <button type="button" className="quiet" disabled={busy}
                onClick={() => update.mutate({ state: 'shortlisted' })}>
                Shortlist
              </button>
            )}
            {prospect.state !== 'skipped' && (
              <button type="button" className="text-button" disabled={busy} onClick={() => setSkipping(true)}>Skip</button>
            )}
            {!open && (
              <button type="button" className="text-button" disabled={busy} onClick={() => update.mutate({ state: 'open' })}>
                Reopen
              </button>
            )}
          </div>
        )}
      </div>
      {skipping && (
        <SkipForm pending={update.isPending} onCancel={() => setSkipping(false)}
          onSkip={skipReason => update.mutate({ state: 'skipped', skipReason })} />
      )}
      <ErrorMessage error={read.error ?? update.error} />
    </li>
  );
}

function SkipForm({ pending, onSkip, onCancel }: {
  pending: boolean; onSkip: (reason: string) => void; onCancel: () => void;
}) {
  const [reason, setReason] = useState('');
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const text = reason.trim();
    if (text) onSkip(text);
  }
  let label = 'Skip it';
  if (pending) label = 'Skipping…';
  return (
    <form className={styles.skip} onSubmit={submit}>
      <label>
        Why skip it
        <input value={reason} required maxLength={prospectLimits.skipReason} placeholder="Not about salons"
          onChange={event => setReason(event.target.value)} autoFocus />
      </label>
      <div className={mentions.actions}>
        <button className="primary" disabled={pending}>{label}</button>
        <button type="button" className="quiet" onClick={onCancel}>Cancel</button>
      </div>
    </form>
  );
}

function ImportForm({ project }: { project: Project }) {
  const client = useQueryClient();
  const [text, setText] = useState('');
  const [note, setNote] = useState('');
  const [problem, setProblem] = useState<string | null>(null);
  const addresses = linesOf(text);
  const send = useMutation({
    mutationFn: () => {
      const body: { addresses: string[]; note?: string } = { addresses };
      const trimmed = note.trim();
      if (trimmed) body.note = trimmed;
      return research<ProspectImport>(projectPath(project) + '/prospects/import', 'POST', body);
    },
    onSuccess: result => {
      setText(result.refused.map(item => item.line).join('\n'));
      return invalidateProspects(client, project);
    },
  });
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    let found: string | null = null;
    if (!addresses.length) found = 'Paste at least one address.';
    const extra = addresses.length - prospectLimits.imports;
    if (extra > 0) found = 'Import 200 addresses at most at a time: remove ' + extra + '.';
    setProblem(found);
    if (!found) send.mutate();
  }
  let label = 'Import';
  if (send.isPending) label = 'Importing…';
  const result = send.data;
  return (
    <form className={mentions.form + ' ' + styles.inner} onSubmit={submit}>
      <label className={styles.field}>
        <span className={mentions.label}>
          Page addresses or sites, one per line
          <span className={mentions.count}>{addresses.length} of {prospectLimits.imports}</span>
        </span>
        <textarea rows={5} value={text} placeholder={'https://blog.example.com/best-tools\nexample.org'}
          onChange={event => setText(event.target.value)} />
      </label>
      <label className={styles.field}>
        Where they come from (optional)
        <input value={note} maxLength={prospectLimits.note} placeholder="A newsletter list"
          onChange={event => setNote(event.target.value)} />
      </label>
      <p className="muted">A bare site such as example.org stands for the whole site.</p>
      {problem && <p className="notice error" role="alert">{problem}</p>}
      {result && (
        <div className="notice" role="status">
          <p>{importLine(result)}</p>
          {result.refused.length > 0 && (
            <ul className={styles.refused}>
              {result.refused.map(item => <li key={item.line}>{item.line}: {item.reason}</li>)}
            </ul>
          )}
        </div>
      )}
      <ErrorMessage error={send.error} />
      <div className={mentions.actions}>
        <button className="primary" disabled={send.isPending}>{label}</button>
      </div>
    </form>
  );
}

function Targeting({ project }: { project: Project }) {
  const settings = useQuery({
    queryKey: ['outreach-targeting', project.id],
    queryFn: ({ signal }) => research<OutreachTargeting>(projectPath(project) + '/outreach/targeting', 'GET', undefined,
      undefined, signal),
  });
  return (
    <div className={styles.inner}>
      <ErrorMessage error={settings.error} />
      {settings.isPending && <p role="status">Loading targeting…</p>}
      {settings.data && <TargetingForm project={project} data={settings.data} />}
      {settings.data && <BlockedDomainsForm project={project} domains={settings.data.blockedDomains} />}
    </div>
  );
}

function TargetingForm({ project, data }: { project: Project; data: OutreachTargeting }) {
  const client = useQueryClient();
  const [revision, setRevision] = useState(data.revision);
  const [skipped, setSkipped] = useState<ProspectReasonKind[]>(data.skipReasons);
  const [languageText, setLanguageText] = useState(data.languages.join(', '));
  const [problem, setProblem] = useState<string | null>(null);
  const [stale, setStale] = useState(false);
  const save = useMutation({
    mutationFn: (languages: string[]) => research<OutreachTargeting>(projectPath(project) + '/outreach/targeting', 'PUT',
      { revision, skipReasons: skipped, languages }),
    onSuccess: saved => {
      setRevision(saved.revision);
      setStale(false);
      client.setQueryData(['outreach-targeting', project.id], saved);
    },
    onError: async failure => {
      const changed = failure instanceof ApiError && failure.status === 409;
      if (!changed) return;
      const latest = await research<OutreachTargeting>(projectPath(project) + '/outreach/targeting');
      setRevision(latest.revision);
      setStale(true);
    },
  });
  function toggle(kind: ProspectReasonKind, checked: boolean) {
    if (checked) setSkipped([...skipped, kind]);
    if (!checked) setSkipped(skipped.filter(item => item !== kind));
  }
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const languages = languageList(languageText);
    const found = languageProblem(languages);
    setProblem(found);
    if (!found) save.mutate(languages);
  }
  let label = 'Save targeting';
  if (save.isPending) label = 'Saving…';
  const failure = stale ? null : save.error;
  return (
    <form className={mentions.form} onSubmit={submit}>
      <fieldset>
        <legend>Leave out prospects found only because they</legend>
        {targetingKinds.map(kind => (
          <label key={kind} className="check">
            <input type="checkbox" checked={skipped.includes(kind)} onChange={event => toggle(kind, event.target.checked)} />
            {reasonLabels[kind]}
          </label>
        ))}
      </fieldset>
      <label className={styles.field}>
        Languages to keep
        <input value={languageText} placeholder="en, fr" onChange={event => setLanguageText(event.target.value)} />
      </label>
      <p className="muted">
        Leave the languages empty to keep every language. A page in another language, or one whose language Pinler does
        not know, cannot be shortlisted. The next search for prospects skips open ones found only for reasons you leave
        out.
      </p>
      {problem && <p className="notice error" role="alert">{problem}</p>}
      {stale && (
        <p className="notice" role="status">
          Someone changed the targeting since you opened it. Save again to keep these choices.
        </p>
      )}
      {save.isSuccess && !stale && <p className="notice" role="status">Targeting saved.</p>}
      <ErrorMessage error={failure} />
      <div className={mentions.actions}>
        <button className="primary" disabled={save.isPending}>{label}</button>
      </div>
    </form>
  );
}

function BlockedDomainsForm({ project, domains }: { project: Project; domains: string[] }) {
  const client = useQueryClient();
  const [text, setText] = useState('');
  const path = projectPath(project) + '/outreach/blocked-domains';
  const settled = () => {
    void client.invalidateQueries({ queryKey: ['outreach-targeting', project.id] });
    return invalidateProspects(client, project);
  };
  const block = useMutation({
    mutationFn: (list: string[]) => research<BlockedDomains>(path, 'POST', { domains: list }),
    onSuccess: () => {
      setText('');
      return settled();
    },
  });
  const unblock = useMutation({
    mutationFn: (domain: string) => research<BlockedDomains>(path + '/unblock', 'POST', { domains: [domain] }),
    onSuccess: settled,
  });
  const typed = linesOf(text);
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (typed.length) block.mutate(typed);
  }
  let label = 'Block';
  if (block.isPending) label = 'Blocking…';
  const skipped = block.data?.skipped ?? 0;
  return (
    <form className={mentions.form + ' ' + styles.blocked} onSubmit={submit}>
      <h3>Blocked sites</h3>
      {!domains.length && <p className="muted">No site is blocked.</p>}
      {domains.length > 0 && (
        <ul className={styles.domains}>
          {domains.map(domain => (
            <li key={domain}>
              <span>{domain}</span>
              <button type="button" className="text-button" disabled={unblock.isPending}
                aria-label={'Unblock ' + domain} onClick={() => unblock.mutate(domain)}>
                Unblock
              </button>
            </li>
          ))}
        </ul>
      )}
      <label className={styles.field}>
        Sites never to approach, one per line
        <textarea rows={3} value={text} placeholder="example.com" onChange={event => setText(event.target.value)} />
      </label>
      <p className="muted">A blocked site covers its subdomains. Its open and shortlisted prospects are skipped.</p>
      {block.isSuccess && skipped > 0 && (
        <p className="notice" role="status">Skipped {countOf(skipped, 'prospect', 'prospects')} on the blocked sites.</p>
      )}
      <ErrorMessage error={block.error ?? unblock.error} />
      <div className={mentions.actions}>
        <button className="quiet" disabled={block.isPending || !typed.length}>{label}</button>
      </div>
    </form>
  );
}
