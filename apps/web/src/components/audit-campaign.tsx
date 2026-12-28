'use client';
import { useEffect, useRef, useState } from 'react';
import Link from 'next/link';
import { useRouter, useSearchParams } from 'next/navigation';
import { useQuery } from '@tanstack/react-query';
import { research } from '../lib/client';
import {
  auditDate,
  campaignHref,
  coverageLabel,
  methodLabel,
  type AuditCampaignPage,
  type AuditDates
} from '../lib/audit-history';
import { AuditChanges } from './audit-changes';
import { AuditDateFilter } from './audit-date-filter';
import { Empty, ErrorMessage, Status } from './shared';
import style from './audit-history.module.css';

const recordedCounts = [
  ['inspectedPages', 'Pages inspected'],
  ['findingCount', 'Page findings']
] as const;
const changeCounts = [
  ['comparablePages', 'Comparable pages'],
  ['newlyReported', 'Newly reported'],
  ['noLongerReported', 'No longer reported'],
  ['unknown', 'Unverified changes']
] as const;

function Count({ label, value }: { label: string; value: number | null }) {
  return (
    <td className={style.count}>
      <span className={style.mobileLabel} aria-hidden="true">{label}</span>
      {value ?? <span className={style.unknown}>Unknown</span>}
    </td>
  );
}

function CampaignRows({ page, base, projectId }: { page: AuditCampaignPage; base: string; projectId: string }) {
  const [selectedId, setSelectedId] = useState<string>();
  const selected = page.items.find(run => run.runId === selectedId);
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    if (selectedId) heading.current?.focus();
  }, [selectedId]);
  function compare(runId: string) {
    if (selectedId === runId) heading.current?.focus();
    else setSelectedId(runId);
  }
  return (
    <>
      <table className={style.trendTable} aria-label="Audits in this campaign">
        <thead>
          <tr>
            <th scope="col">Audit and coverage</th>
            {[...recordedCounts, ...changeCounts].map(([key, label]) => (
              <th scope="col" key={key}>{label}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {page.items.map(({ comparison, ...run }) => (
            <tr key={run.runId}>
              <th scope="row">
                <Link href={base + '/runs/' + run.runId}>
                  <time dateTime={run.createdAt}>{auditDate(run.createdAt)}</time> · {run.runId.slice(0, 8)}
                </Link>
                <span className={style.runCoverage}>
                  <Status status={run.status} /> {coverageLabel[run.coverage]}
                </span>
                {comparison && (
                  <button className="text-button" type="button" onClick={() => compare(run.runId)}>
                    Compare findings<span className={style.srOnly}> for audit {run.runId.slice(0, 8)}</span>
                  </button>
                )}
              </th>
              {recordedCounts.map(([key, label]) => <Count key={key} label={label} value={run[key]} />)}
              {comparison ? (
                changeCounts.map(([key, label]) => <Count key={key} label={label} value={comparison[key]} />)
              ) : (
                <td colSpan={4} className={style.noBaseline}>
                  {run.status === 'completed' ? 'No earlier completed audit in this period' : 'Comparison requires a completed audit'}
                </td>
              )}
            </tr>
          ))}
        </tbody>
      </table>
      {selected?.comparison && (
        <div className={style.section}>
          <div>
            <h3 ref={heading} tabIndex={-1}>Selected comparison</h3>
            <p>
              <Link href={base + '/runs/' + selected.comparison.baselineRunId}>
                Baseline audit {selected.comparison.baselineRunId.slice(0, 8)}
              </Link>
              {' · '}
              <Link href={base + '/runs/' + selected.runId}>Current audit {selected.runId.slice(0, 8)}</Link>
            </p>
          </div>
          <AuditChanges
            key={selected.runId}
            base={base}
            path={'projects/' + encodeURIComponent(projectId) + '/audit-history/' + selected.comparison.baselineRunId + '/compare/' + selected.runId}
          />
        </div>
      )}
    </>
  );
}

export function AuditCampaign({ base, projectId, anchor }: { base: string; projectId: string; anchor: string }) {
  const router = useRouter();
  const search = useSearchParams();
  const dates: AuditDates = { from: search.get('from') ?? '', to: search.get('to') ?? '' };
  const offset = Number(search.get('offset') ?? 0);
  const view = search.get('view') ?? undefined;
  const limit = 10;
  const params = new URLSearchParams({ anchorRunId: anchor, limit: String(limit), offset: String(offset) });
  if (dates.from) params.set('from', dates.from);
  if (dates.to) params.set('to', dates.to);
  const path = 'projects/' + encodeURIComponent(projectId) + '/audit-campaign?' + params;
  const query = useQuery({
    queryKey: ['audit-campaign', path],
    queryFn: ({ signal }) => research<AuditCampaignPage>(path, 'GET', undefined, undefined, signal)
  });
  const page = query.data;
  const href = (next: AuditDates, start = 0) => campaignHref(base, anchor, next, start, view);
  const historyHref = base + '/audit-history' + (view ? '?view=' + encodeURIComponent(view) : '');
  return (
    <section className={'panel ' + style.section + ' ' + style.campaign}>
      <div><Link href={historyHref}>Back to audit history</Link></div>
      <header>
        <h2>Campaign trend</h2>
        {page && <p className={style.scope}>{methodLabel[page.scope.discovery]} · {page.scope.startUrl ?? 'Starting URL unavailable'}</p>}
      </header>
      {page && (
        <details className={style.scope}>
          <summary>Campaign scope</summary>
          <dl className={style.facts}>
            <div><dt>Reference audit</dt><dd><Link href={base + '/runs/' + anchor}>{anchor.slice(0, 8)}</Link></dd></div>
            <div><dt>Page limit</dt><dd>{page.scope.pageLimit ?? 'Unknown'}</dd></div>
            {page.scope.sitemapUrl && <div><dt>Sitemap</dt><dd>{page.scope.sitemapUrl}</dd></div>}
            <div><dt>Series</dt><dd><code>{page.scope.series}</code></dd></div>
          </dl>
        </details>
      )}
      <p>Each completed audit compares with the previous completed audit in the same scope and UTC date range.</p>
      <AuditDateFilter
        key={dates.from + '/' + dates.to}
        dates={dates}
        apply={(next) => router.push(href(next), { scroll: false })}
      />
      <ErrorMessage error={query.error} />
      {query.isError && <div><button type="button" onClick={() => query.refetch()}>Retry campaign</button></div>}
      {query.isLoading && <p role="status">Loading campaign trend…</p>}
      {page && <>
        {page.items.length ? (
          <CampaignRows key={path} page={page} base={base} projectId={projectId} />
        ) : page.offset > 0 ? (
          <Empty title="No audits on this page"><Link href={href(dates)}>Go to the first page</Link></Empty>
        ) : (
          <Empty title="No campaign audits in this period"><p>Change the UTC date range to see other runs for this scope.</p></Empty>
        )}
        {(page.offset > 0 || page.hasMore) && (
          <nav aria-label="Campaign pages" className={style.controls}>
            {page.offset > 0 && <Link href={href(dates, Math.max(0, page.offset - page.limit))} scroll={false}>Newer campaign audits</Link>}
            <span>Page {Math.floor(page.offset / page.limit) + 1}</span>
            {page.hasMore && <Link href={href(dates, page.offset + page.limit)} scroll={false}>Older campaign audits</Link>}
          </nav>
        )}
      </>}
    </section>
  );
}
