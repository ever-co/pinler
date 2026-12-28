'use client';
import { useState } from 'react';
import Link from 'next/link';
import { useQuery } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { AuditComparison } from '../lib/audit-history';
import { ErrorMessage } from './shared';
import style from './audit-history.module.css';

const states = {
  inspected: 'HTML inspected',
  unavailable: 'Attempted, unavailable',
  discovered: 'Discovered, uninspected',
  unobserved: 'Unobserved'
};
const changes = {
  both: 'Reported in both',
  'newly-reported': 'Newly reported',
  'no-longer-reported': 'No longer reported',
  unknown: 'Change unknown'
};
function EvidenceLinks({
  base,
  runId,
  evidence,
  label
}: {
  base: string;
  runId: string;
  evidence: number[];
  label: string;
}) {
  return (
    <>
      {evidence.map((n) => (
        <Link key={n} href={base + '/runs/' + runId + '#run-' + runId + '-observation-' + n}>
          {label} evidence {n + 1}
        </Link>
      ))}
    </>
  );
}
export function AuditChanges({ base, path }: { base: string; path: string }) {
  const [offset, setOffset] = useState(0);
  const size = 10;
  const query = useQuery({
    queryKey: ['audit-changes', path, offset],
    queryFn: ({ signal }) =>
      research<AuditComparison>(path + '?limit=' + size + '&offset=' + offset, 'GET', undefined, undefined, signal)
  });
  const report = query.data;
  return (
    <section className={'panel ' + style.section}>
      <h2>Page findings</h2>
      <p>
        A change requires evidence of the same check on both inspected pages. Missing coverage leaves the change
        unknown.
      </p>
      <ErrorMessage error={query.error} />
      {query.isError && (
        <button type="button" onClick={() => query.refetch()}>
          Retry comparison
        </button>
      )}
      {query.isLoading && <p role="status">Loading page evidence…</p>}
      {report && (
        <>
          {!report.totalPages && <p>No page evidence was recorded in either audit.</p>}
          {report.pages.map((page) => (
            <article className={style.entry} key={page.url}>
              <h3>{page.url}</h3>
              <dl className={style.facts}>
                <div>
                  <dt>Baseline</dt>
                  <dd>{states[page.baseline]}</dd>
                </div>
                <div>
                  <dt>Current</dt>
                  <dd>{states[page.current]}</dd>
                </div>
              </dl>
              {page.findings.length ? (
                <ul className={style.findings}>
                  {page.findings.map((f) => (
                    <li key={f.key}>
                      <strong>{f.title}</strong>
                      <span>{changes[f.state]}</span>
                      {f.reason && <small className={style.explanation}>{f.reason}</small>}
                      <div className={style.links}>
                        <EvidenceLinks
                          base={base}
                          runId={report.baseline.id}
                          evidence={f.baselineEvidence}
                          label="Baseline"
                        />
                        <EvidenceLinks
                          base={base}
                          runId={report.current.id}
                          evidence={f.currentEvidence}
                          label="Current"
                        />
                      </div>
                    </li>
                  ))}
                </ul>
              ) : (
                <p>
                  {page.baseline === 'inspected' && page.current === 'inspected'
                    ? 'Neither audit reported a page finding.'
                    : 'No page findings recorded. Coverage differs or is unavailable.'}
                </p>
              )}
            </article>
          ))}
          {report.totalPages > size && (
            <nav aria-label="Page findings pagination" className={style.controls}>
              <button type="button" disabled={!offset} onClick={() => setOffset(offset - size)}>
                Previous pages
              </button>
              <span>
                {offset + 1}–{offset + report.pages.length} of {report.totalPages} pages
              </span>
              <button
                type="button"
                disabled={offset + size >= report.totalPages}
                onClick={() => setOffset(offset + size)}
              >
                Next pages
              </button>
            </nav>
          )}
        </>
      )}
    </section>
  );
}
