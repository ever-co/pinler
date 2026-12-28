'use client';
import { useEffect, useState } from 'react';
import { QueryClient, QueryClientProvider, useMutation, useQuery } from '@tanstack/react-query';
import type { AgencyCoverage, CitationBucket } from '@ever-pinler/plugin-sdk';
import { research } from '../lib/client';
import { downloadFile } from '../lib/export';
import { citationLabels } from '../lib/citation-labels';
import { ErrorMessage } from './shared';
import { ProductLogo } from './product-logo';
import styles from './agency.module.css';

export function AgencySummary({
  reportId,
  projectId,
  credential,
}: {
  reportId: string;
  projectId?: string;
  credential?: string;
}) {
  const [offset, setOffset] = useState(0);
  const size = 5;
  async function read(limit: number, skip: number, signal?: AbortSignal): Promise<AgencyCoverage> {
    const params = '?limit=' + limit + '&offset=' + skip;
    if (projectId)
      return research(
        'projects/' + projectId + '/agency-reports/' + reportId + '/summary' + params,
        'GET',
        undefined,
        undefined,
        signal,
      );
    const res = await fetch('/api/shared/agency/' + reportId + params, {
      headers: { Authorization: 'Bearer ' + credential },
      credentials: 'omit',
      cache: 'no-store',
      referrerPolicy: 'no-referrer',
      signal,
    });
    if (!res.ok) throw new Error('The shared report is unavailable. Its owner can issue a fresh link.');
    return res.json();
  }
  const result = useQuery({
    queryKey: ['agency-summary', projectId ?? 'shared', reportId, offset],
    queryFn: ({ signal }) => read(size, offset, signal),
    retry: false,
  });
  // Reauthorize a fresh, bounded export each time. A previously displayed page may have been revoked.
  const exportData = useMutation({
    mutationFn: () => read(20, 0),
    onSuccess: (data) =>
      downloadFile('agency-citation-coverage.json', JSON.stringify(data, null, 2), 'application/json'),
    onError: () => void result.refetch(),
  });
  const data = result.isSuccess ? result.data : undefined;
  useEffect(() => {
    if (data && offset > 0 && offset >= data.totalSources)
      setOffset(Math.max(0, (Math.ceil(data.totalSources / size) - 1) * size));
  }, [data, offset]);
  return (
    <section className="panel">
      <h2>{data?.title ?? 'Agency coverage'}</h2>
      <ErrorMessage error={result.error || exportData.error} />
      {result.isPending && <p role="status">Loading approved coverage…</p>}
      {data && (
        <>
          <p>
            {data.totalSources} approved {data.totalSources === 1 ? 'source' : 'sources'}. Counts cover the full
            recorded history of each approved project.
          </p>
          <dl className={styles.counts}>
            {Object.entries(citationLabels).map(([bucket, label]) => (
              <div key={bucket}>
                <dt>{label}</dt>
                <dd>{data.coverage[bucket as CitationBucket]}</dd>
              </div>
            ))}
          </dl>
          {data.sources.map((source, index) => (
            <details key={offset + index} className={styles.source}>
              <summary>{source.label}</summary>
              <dl className={styles.counts}>
                {Object.entries(citationLabels).map(([bucket, label]) => (
                  <div key={bucket}>
                    <dt>{label}</dt>
                    <dd>{source.coverage[bucket as CitationBucket]}</dd>
                  </div>
                ))}
              </dl>
            </details>
          ))}
          {data.totalSources > size && (
            <div className="pager">
              <button disabled={!offset} onClick={() => setOffset(offset - size)}>
                Previous sources
              </button>
              <span>
                {offset + 1}–{Math.min(offset + size, data.totalSources)} of {data.totalSources}
              </span>
              <button disabled={offset + size >= data.totalSources} onClick={() => setOffset(offset + size)}>
                Next sources
              </button>
            </div>
          )}
        </>
      )}
      <div className={styles.controls}>
        {data && <button disabled={exportData.isPending} onClick={() => exportData.mutate()}>Download approved counts</button>}
        <button onClick={() => void result.refetch()} disabled={result.isFetching}>Refresh coverage</button>
      </div>
    </section>
  );
}
export function SharedAgencyReport({ reportId }: { reportId: string }) {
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
  }, [client, reportId]);
  return (
    <main className={styles.shared}>
      <header>
        <ProductLogo />
        <h1>Shared agency report</h1>
      </header>
      {credential === null ? (
        <p role="status">Opening shared report…</p>
      ) : /^pshr_[A-Za-z0-9_-]{43}$/.test(credential) ? (
        <QueryClientProvider client={client}>
          <AgencySummary key={credential} reportId={reportId} credential={credential} />
        </QueryClientProvider>
      ) : (
        <p role="alert">Open the complete link supplied by the report owner.</p>
      )}
    </main>
  );
}
