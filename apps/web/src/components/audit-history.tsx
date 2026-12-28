'use client';
import { useState } from 'react';
import Link from 'next/link';
import { useSearchParams } from 'next/navigation';
import { useQuery } from '@tanstack/react-query';
import { research } from '../lib/client';
import {
  auditDate,
  methodLabel,
  coverageLabel,
  campaignHref,
  type AuditDates,
  type AuditHistoryPage,
  type HistoricalAudit
} from '../lib/audit-history';
import { Empty, ErrorMessage, Status } from './shared';
import { AuditChanges } from './audit-changes';
import { AuditCampaign } from './audit-campaign';
import { AuditDateFilter } from './audit-date-filter';
import { SavedReport, SaveReportView } from './save-report-view';
import type { AuditReference, SavedView } from '../lib/saved-views';
import style from './audit-history.module.css';

type SelectedAudit = Pick<HistoricalAudit, 'id' | 'createdAt'> & { scope: { series: string } };
function storedAudit(run?: AuditReference): SelectedAudit | undefined {
  return run && { id: run.id, createdAt: run.createdAt, scope: { series: run.series } };
}
function Selection({ label, run, base }: { label: string; run?: SelectedAudit; base: string }) {
  return (
    <div>
      <dt>{label}</dt>
      <dd>
        {run ? (
          <Link href={base + '/runs/' + run.id}>
            {auditDate(run.createdAt)} · {run.id.slice(0, 8)}
          </Link>
        ) : (
          'Select from history'
        )}
      </dd>
    </div>
  );
}
function HistoryEntry({
  run,
  base,
  select,
  campaign,
  baseline,
  current
}: {
  run: HistoricalAudit;
  base: string;
  select: (slot: 'baseline' | 'current', value: HistoricalAudit) => void;
  campaign: string;
  baseline?: string;
  current?: string;
}) {
  return (
    <article className={style.entry}>
      <div className={style.runTitle}>
        <h3>
          <Link href={base + '/runs/' + run.id}>
            {auditDate(run.createdAt)} · {run.id.slice(0, 8)}
          </Link>
        </h3>
        <Status status={run.status} />
      </div>
      <p>
        {methodLabel[run.scope.discovery]} · {run.scope.startUrl ?? 'Starting URL unavailable'}
      </p>
      <dl className={style.facts}>
        <div>
          <dt>Scope coverage</dt>
          <dd>{coverageLabel[run.coverage]}</dd>
        </div>
        <div>
          <dt>Pages inspected</dt>
          <dd>{run.inspected ?? 'Unknown'}</dd>
        </div>
        <div>
          <dt>Page findings</dt>
          <dd>{run.findings ?? 'Unknown'}</dd>
        </div>
      </dl>
      <details>
        <summary>Recorded scope</summary>
        <dl className={style.facts}>
          <div>
            <dt>Page limit</dt>
            <dd>{run.scope.pageLimit ?? 'Unknown'}</dd>
          </div>
          <div>
            <dt>Attempted but unavailable</dt>
            <dd>{run.unavailable ?? 'Unknown'}</dd>
          </div>
          <div>
            <dt>Remaining in queue</dt>
            <dd>{run.scope.discovery === 'snapshot' ? 'Not applicable' : (run.remaining ?? 'Unreported')}</dd>
          </div>
          {run.scope.sitemapUrl && (
            <div>
              <dt>Sitemap</dt>
              <dd>{run.scope.sitemapUrl}</dd>
            </div>
          )}
          <div>
            <dt>Series</dt>
            <dd>
              <code>{run.scope.series}</code>
            </dd>
          </div>
        </dl>
        {run.reasons.length > 0 && (
          <ul>
            {run.reasons.map((reason) => (
              <li key={reason}>{reason}</li>
            ))}
          </ul>
        )}
      </details>
      <div className={style.controls}>
        <Link href={campaign}>View campaign trend</Link>
        {run.status === 'completed' && (
          <>
            <button type="button" aria-pressed={baseline === run.id} onClick={() => select('baseline', run)}>
              Use as baseline
            </button>
            <button type="button" aria-pressed={current === run.id} onClick={() => select('current', run)}>
              Use as current
            </button>
            {baseline && current && (run.id === baseline || run.id === current) && (
              <a href="#audit-comparison">View comparison</a>
            )}
          </>
        )}
      </div>
    </article>
  );
}

export function AuditHistory({ base, projectId }: { base: string; projectId: string }) {
  const campaign = useSearchParams().get('campaign');
  if (campaign !== null) {
    return <AuditCampaign key={projectId + campaign} base={base} projectId={projectId} anchor={campaign} />;
  }
  return (
    <SavedReport base={base} projectId={projectId} report="audit-history">
      {(view) => <AuditWorkspace key={view?.id ?? 'new'} base={base} projectId={projectId} view={view} />}
    </SavedReport>
  );
}

function AuditWorkspace({ base, projectId, view }: { base: string; projectId: string; view?: SavedView }) {
  const [dates, setDates] = useState({ from: String(view?.filters.from ?? ''), to: String(view?.filters.to ?? '') });
  const [offset, setOffset] = useState(Number(view?.filters.offset ?? 0));
  const [pair, setPair] = useState<{ baseline?: SelectedAudit; current?: SelectedAudit }>({
    baseline: storedAudit(view?.selections?.baseline),
    current: storedAudit(view?.selections?.current)
  });
  const size = 10;
  const params = new URLSearchParams({ limit: String(size), offset: String(offset) });
  if (dates.from) params.set('from', dates.from);
  if (dates.to) params.set('to', dates.to);
  const path = 'projects/' + encodeURIComponent(projectId) + '/audit-history';
  const history = useQuery({
    queryKey: ['audit-history', path, dates, offset],
    queryFn: ({ signal }) =>
      research<AuditHistoryPage>(path + '?' + params.toString(), 'GET', undefined, undefined, signal)
  });
  function apply(next: AuditDates) {
    setOffset(0);
    if (next.from !== dates.from || next.to !== dates.to) setPair({});
    setDates(next);
  }
  function select(slot: 'baseline' | 'current', run: HistoricalAudit) {
    setPair((value) => ({ ...value, [slot]: run }));
  }
  const { baseline, current } = pair;
  const mismatch =
    baseline &&
    current &&
    (baseline.createdAt >= current.createdAt
      ? 'Select a baseline earlier than the current audit.'
      : baseline.scope.series !== current.scope.series
        ? 'These audits have different recorded scopes. Choose two runs from the same series.'
        : '');
  return (
    <>
      <section className={'panel ' + style.section}>
        <div>
          <h2>Audit timeline</h2>
          <p>Review this project's Site audit runs. Filter by run date in UTC or leave the dates open.</p>
        </div>
        <AuditDateFilter dates={dates} apply={apply} />
        <ErrorMessage error={history.error} />
        {history.isError && (
          <div>
            <button type="button" onClick={() => history.refetch()}>
              Retry history
            </button>
          </div>
        )}
        {history.isLoading && <p role="status">Loading audit history…</p>}
        {history.data && (
          <>
            {!history.data.items.length && (
              <Empty title="No audits in this period">
                <p>Change the date range or start a site audit from New research.</p>
              </Empty>
            )}
            {history.data.items.map((run) => (
              <HistoryEntry
                key={run.id}
                run={run}
                base={base}
                select={select}
                campaign={campaignHref(base, run.id, dates, 0, view?.id)}
                baseline={baseline?.id}
                current={current?.id}
              />
            ))}
            {(history.data.hasMore || offset > 0) && (
              <nav aria-label="Audit history pages" className={style.controls}>
                <button type="button" disabled={offset === 0} onClick={() => setOffset(Math.max(0, offset - size))}>
                  Newer audits
                </button>
                <span>Page {Math.floor(offset / size) + 1}</span>
                <button type="button" disabled={!history.data.hasMore} onClick={() => setOffset(offset + size)}>
                  Older audits
                </button>
              </nav>
            )}
          </>
        )}
      </section>
      <section className={'panel ' + style.section}>
        <div>
          <h2 id="audit-comparison" tabIndex={-1}>
            Compare two audits
          </h2>
          <p>
            Select a baseline and a later audit with the same starting URL, collection method and recorded settings.
          </p>
        </div>
        <dl className={style.facts}>
          <Selection label="Baseline audit" run={baseline} base={base} />
          <Selection label="Current audit" run={current} base={base} />
        </dl>
        {mismatch && <p role="status">{mismatch}</p>}
      </section>
      {!mismatch && (
        <SaveReportView
          base={base}
          projectId={projectId}
          report="audit-history"
          view={view}
          filters={{
            ...(dates.from ? { from: dates.from } : {}),
            ...(dates.to ? { to: dates.to } : {}),
            ...(baseline ? { baselineId: baseline.id } : {}),
            ...(current ? { currentId: current.id } : {}),
            ...(offset ? { offset } : {})
          }}
        />
      )}
      {baseline && current && !mismatch && (
        <AuditChanges
          key={baseline.id + current.id}
          base={base}
          path={path + '/' + baseline.id + '/compare/' + current.id}
        />
      )}
    </>
  );
}
