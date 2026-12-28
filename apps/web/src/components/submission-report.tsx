'use client';
import { useEffect, useState, type ReactNode } from 'react';
import Link from 'next/link';
import { QueryClient, QueryClientProvider, useQuery } from '@tanstack/react-query';
import { collectPages, research } from '../lib/client';
import { safeUrl } from '../lib/models';
import { displayDate, isReportShareToken, listingFacts, reportCounts, reportSiteNotes, sentByLabel, stateLabel,
  type OwnSiteFigures, type SharedSubmissionReport, type SubmissionReportLine, type SubmissionSummary } from '../lib/submissions';
import { ProductLogo } from './product-logo';
import { ErrorMessage } from './shared';
import { readProfile } from './submissions';
import styles from './submission-report.module.css';

// A print page lives outside the workspace, so it brings its own query client.
export function ReportQueries({ children }: { children: ReactNode }) {
  const [client] = useState(() => new QueryClient({ defaultOptions: { queries: { retry: false } } }));
  return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
}

export function PrintableSubmissionReport({ projectId }: { projectId: string }) {
  return (
    <ReportQueries>
      <SubmissionReport projectId={projectId} />
    </ReportQueries>
  );
}

function reportTitle(product: string | undefined) {
  if (!product) return 'Submissions report';
  return product + ' submissions report';
}

function entryCount(count: number) {
  if (count === 1) return '1 entry';
  return count + ' entries';
}

export function dateOr(value: string | null, missing: string) {
  if (!value) return missing;
  return displayDate(value);
}

function SubmissionReport({ projectId }: { projectId: string }) {
  const root = 'projects/' + encodeURIComponent(projectId);
  const profile = useQuery({
    queryKey: ['product-profile', projectId],
    queryFn: ({ signal }) => readProfile(root + '/profile', signal),
  });
  const lines = useQuery({
    queryKey: ['submission-report', projectId],
    queryFn: ({ signal }) => collectPages<SubmissionReportLine>(root + '/submissions/report', signal),
  });
  const summary = useQuery({
    queryKey: ['submission-summary', projectId],
    queryFn: ({ signal }) => research<SubmissionSummary>(root + '/submissions/summary', 'GET', undefined, undefined, signal),
  });
  const hasLines = Boolean(lines.data?.length);
  return (
    <main className={styles.report}>
      <header className={styles.header}>
        <ProductLogo />
        <div className={styles.actions}>
          <Link href={'/projects/' + encodeURIComponent(projectId) + '/submissions'}>Back to Submissions</Link>
          <button type="button" className="primary" disabled={!hasLines} onClick={() => window.print()}>
            Print or save as PDF
          </button>
        </div>
      </header>
      <h1>{reportTitle(profile.data?.name)}</h1>
      <ErrorMessage error={lines.error ?? profile.error ?? summary.error} />
      {lines.isPending && <p role="status">Loading the report…</p>}
      {lines.data?.length === 0 && <p>No entries yet. Prepare one from Submissions, then come back for the report.</p>}
      {hasLines && <ReportBody lines={lines.data ?? []} readAt={lines.dataUpdatedAt} ownSite={summary.data?.ownSite} />}
    </main>
  );
}

const sharedPageSize = 200;
const sharedUnavailable = 'This shared report is unavailable. Ask its owner for a fresh link.';
const incompleteLink = new Error("Open the complete link the report's owner sent you.");

async function readSharedPage(projectId: string, credential: string, offset: number, signal: AbortSignal) {
  const address = '/api/shared/submissions/' + encodeURIComponent(projectId) + '?limit=' + sharedPageSize + '&offset=' + offset;
  const res = await fetch(address, { headers: { Authorization: 'Bearer ' + credential }, credentials: 'omit',
    cache: 'no-store', referrerPolicy: 'no-referrer', signal });
  if (!res.ok) throw new Error(sharedUnavailable);
  return (await res.json()) as SharedSubmissionReport;
}

async function readSharedReport(projectId: string, credential: string, signal: AbortSignal) {
  const report = await readSharedPage(projectId, credential, 0, signal);
  let last = report.entries;
  while (last.length === sharedPageSize) {
    const next = await readSharedPage(projectId, credential, report.entries.length, signal);
    last = next.entries;
    report.entries.push(...last);
  }
  return report;
}

function SharedNotice({ children }: { children: ReactNode }) {
  return (
    <main className={styles.report}>
      <header className={styles.header}>
        <ProductLogo />
      </header>
      <h1>{reportTitle(undefined)}</h1>
      {children}
    </main>
  );
}

// Read by someone outside the workspace, with the token from the link's fragment.
export function SharedSubmissionReportPage({ projectId }: { projectId: string }) {
  const [credential, setCredential] = useState<string | null>(null);
  const [client] = useState(() => new QueryClient({ defaultOptions: { queries: { retry: false, gcTime: 0 } } }));
  useEffect(() => {
    const readFragment = () => {
      client.clear();
      setCredential(window.location.hash.slice(1));
    };
    readFragment();
    window.addEventListener('hashchange', readFragment);
    return () => window.removeEventListener('hashchange', readFragment);
  }, [client]);
  if (credential === null) {
    return <SharedNotice><p role="status">Opening the shared report…</p></SharedNotice>;
  }
  if (!isReportShareToken(credential)) {
    return <SharedNotice><ErrorMessage error={incompleteLink} /></SharedNotice>;
  }
  return (
    <QueryClientProvider client={client}>
      <SharedReport key={credential} projectId={projectId} credential={credential} />
    </QueryClientProvider>
  );
}

function SharedReport({ projectId, credential }: { projectId: string; credential: string }) {
  const report = useQuery({
    queryKey: ['shared-submission-report', projectId],
    queryFn: ({ signal }) => readSharedReport(projectId, credential, signal),
  });
  const lines = report.data?.entries ?? [];
  const hasLines = lines.length > 0;
  return (
    <main className={styles.report}>
      <header className={styles.header}>
        <ProductLogo />
        <div className={styles.actions}>
          <button type="button" className="primary" disabled={!hasLines} onClick={() => window.print()}>
            Print or save as PDF
          </button>
        </div>
      </header>
      <h1>{reportTitle(report.data?.product.name)}</h1>
      {report.data && <p>{report.data.product.summary}</p>}
      <ErrorMessage error={report.error} />
      {report.isPending && <p role="status">Loading the report…</p>}
      {report.data && !hasLines && <p>No entries yet.</p>}
      {hasLines && <ReportBody lines={lines} readAt={report.dataUpdatedAt} ownSite={report.data?.ownSite} />}
      {report.data && <p className="muted">This link works until {displayDate(report.data.expiresAt)}.</p>}
    </main>
  );
}

// Left out until the site has a reading, so a report never asks its reader to measure anything.
function ReportSite({ figures }: { figures?: OwnSiteFigures | null }) {
  if (!figures) return null;
  const notes = reportSiteNotes(figures);
  if (!notes.length) return null;
  return (
    <section className={styles.site} aria-labelledby="report-site">
      <h2 id="report-site">Product site</h2>
      {notes.map((note) => (
        <p key={note}>{note}</p>
      ))}
    </section>
  );
}

function ReportBody({ lines, readAt, ownSite }: {
  lines: SubmissionReportLine[];
  readAt: number;
  ownSite?: OwnSiteFigures | null;
}) {
  const generated = displayDate(new Date(readAt).toISOString());
  return (
    <>
      <p className="muted">
        {entryCount(lines.length)} · generated {generated}
      </p>
      <dl className={styles.counts} aria-label="Entries by state">
        {reportCounts(lines).map((item) => (
          <div key={item.state}>
            <dt>{stateLabel(item.state)}</dt>
            <dd>{item.count}</dd>
          </div>
        ))}
      </dl>
      <ReportSite figures={ownSite} />
      <div className="table-scroll">
        <table aria-label="Submissions">
          <thead>
            <tr>
              <th>Destination</th>
              <th>State</th>
              <th>Sent by</th>
              <th>First sent</th>
              <th>In this state since</th>
              <th>Last checked</th>
              <th>Address</th>
            </tr>
          </thead>
          <tbody>
            {lines.map((line) => (
              <ReportRow key={line.submissionId} line={line} />
            ))}
          </tbody>
        </table>
      </div>
    </>
  );
}

function ReportRow({ line }: { line: SubmissionReportLine }) {
  const address = safeUrl(line.address ?? undefined);
  const facts = listingFacts(line);
  return (
    <tr>
      <td>{line.destination ?? line.destinationId}</td>
      <td>
        {stateLabel(line.state)}
        {facts.length > 0 && <small>{facts.join(' · ')}</small>}
      </td>
      <td>{sentByLabel(line.route)}</td>
      <td>{dateOr(line.sentAt, 'Not sent')}</td>
      <td>{dateOr(line.stateSince, 'Unknown')}</td>
      <td>{dateOr(line.lastCheckedAt, 'Never')}</td>
      <td className={styles.address}>
        {address && <a href={address}>{address}</a>}
        {!address && 'None'}
      </td>
    </tr>
  );
}
