'use client';
import Link from 'next/link';
import { useQuery } from '@tanstack/react-query';
import { collectPages } from '../lib/client';
import { safeUrl } from '../lib/models';
import { outreachReportCounts, threadStateLabels, type OutreachReportLine } from '../lib/outreach';
import { displayDate } from '../lib/submissions';
import { ProductLogo } from './product-logo';
import { ErrorMessage } from './shared';
import { dateOr, ReportQueries } from './submission-report';
import { readProfile } from './submissions';
import styles from './submission-report.module.css';

export function PrintableOutreachReport({ projectId }: { projectId: string }) {
  return (
    <ReportQueries>
      <OutreachReport projectId={projectId} />
    </ReportQueries>
  );
}

function reportTitle(product: string | undefined) {
  if (!product) return 'Outreach report';
  return product + ' outreach report';
}

function threadCount(count: number) {
  if (count === 1) return '1 thread';
  return count + ' threads';
}

function OutreachReport({ projectId }: { projectId: string }) {
  const root = 'projects/' + encodeURIComponent(projectId);
  const profile = useQuery({
    queryKey: ['product-profile', projectId],
    queryFn: ({ signal }) => readProfile(root + '/profile', signal),
  });
  const lines = useQuery({
    queryKey: ['outreach-report', projectId],
    queryFn: ({ signal }) => collectPages<OutreachReportLine>(root + '/outreach/report', signal),
  });
  const hasLines = Boolean(lines.data?.length);
  return (
    <main className={styles.report}>
      <header className={styles.header}>
        <ProductLogo />
        <div className={styles.actions}>
          <Link href={'/projects/' + encodeURIComponent(projectId) + '/mentions'}>Back to Mentions</Link>
          <button type="button" className="primary" disabled={!hasLines} onClick={() => window.print()}>
            Print or save as PDF
          </button>
        </div>
      </header>
      <h1>{reportTitle(profile.data?.name)}</h1>
      <ErrorMessage error={lines.error ?? profile.error} />
      {lines.isPending && <p role="status">Loading the report…</p>}
      {lines.data?.length === 0 && <p>No threads yet. Mark a pitch as sent under Pitches, then come back for the report.</p>}
      {hasLines && <ReportBody lines={lines.data ?? []} readAt={lines.dataUpdatedAt} />}
    </main>
  );
}

function ReportBody({ lines, readAt }: { lines: OutreachReportLine[]; readAt: number }) {
  const generated = displayDate(new Date(readAt).toISOString());
  return (
    <>
      <p className="muted">
        {threadCount(lines.length)} · generated {generated}
      </p>
      <dl className={styles.counts} aria-label="Threads by state">
        {outreachReportCounts(lines).map((item) => (
          <div key={item.state}>
            <dt>{threadStateLabels[item.state]}</dt>
            <dd>{item.count}</dd>
          </div>
        ))}
      </dl>
      <div className="table-scroll">
        <table aria-label="Outreach threads">
          <thead>
            <tr>
              <th>Page pitched</th>
              <th>Sent to</th>
              <th>State</th>
              <th>Sent</th>
              <th>Follow-ups</th>
              <th>Last reply</th>
              <th>Page with the mention</th>
            </tr>
          </thead>
          <tbody>
            {lines.map((line) => (
              <ReportRow key={line.threadId} line={line} />
            ))}
          </tbody>
        </table>
      </div>
    </>
  );
}

function ReportRow({ line }: { line: OutreachReportLine }) {
  const page = safeUrl(line.page);
  const placement = safeUrl(line.placementUrl ?? undefined);
  const pageName = line.title ?? line.host;
  return (
    <tr>
      <td className={styles.address}>
        {page && <a href={page}>{pageName}</a>}
        {!page && pageName}
      </td>
      <td>{line.recipient ?? 'Unknown'}</td>
      <td>{threadStateLabels[line.state]}</td>
      <td>{dateOr(line.sentAt, 'Unknown')}</td>
      <td>{line.followUpsSent}</td>
      <td>{dateOr(line.lastReplyAt, 'No reply')}</td>
      <td className={styles.address}>
        {placement && <a href={placement}>{placement}</a>}
        {!placement && 'None'}
        {line.placementProblem && <span className={styles.note}>{line.placementProblem}</span>}
      </td>
    </tr>
  );
}
