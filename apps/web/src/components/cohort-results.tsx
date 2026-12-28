'use client';
import { useState } from 'react';
import Link from 'next/link';
import { useQuery } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { CohortGroup, CohortReport, CohortStats, SignalCount } from '../lib/answer-cohorts';
import { ErrorMessage } from './shared';
import styles from './answer-cohorts.module.css';

const statuses = {
  comparable: 'Comparable',
  'unknown-context': 'Incomplete settings',
  'baseline-only': 'Baseline only',
  'current-only': 'Current only'
};
const dateFormat = new Intl.DateTimeFormat('en', { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC' });
const timeFormat = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' });
const changeFormat = new Intl.NumberFormat('en', { maximumFractionDigits: 2, signDisplay: 'exceptZero' });

function Metric({ signal, stats }: { signal: SignalCount; stats: CohortStats }) {
  if (!stats.samples) return <span className="muted">No samples</span>;
  if (!stats.returned) return <span className="muted">No answers</span>;
  return (
    <>
      <span>{signal.known ? signal.positive + ' / ' + signal.known : 'Unknown'}</span>
      {signal.unknown > 0 && (
        <small>
          {signal.known === 0 && '0 known · '}
          {signal.unknown} unknown
        </small>
      )}
    </>
  );
}

function ComparisonTable({ group }: { group: CohortGroup }) {
  return (
    <table className={styles.metrics} aria-label="Mention and citation comparison">
      <thead>
        <tr>
          <th scope="col">Signal</th>
          <th scope="col">Baseline</th>
          <th scope="col">Current</th>
          <th scope="col">Change</th>
        </tr>
      </thead>
      <tbody>
        {(['mention', 'citation'] as const).map((key) => {
          const delta = key === 'mention' ? group.comparison.mentionDeltaPp : group.comparison.citationDeltaPp;
          const missing = [];
          if (!group.baseline[key].known) missing.push('baseline');
          if (!group.current[key].known) missing.push('current');
          return (
            <tr key={key}>
              <th scope="row">{key === 'mention' ? 'Brand mentioned' : 'Site cited'}</th>
              <td>
                <Metric signal={group.baseline[key]} stats={group.baseline} />
              </td>
              <td>
                <Metric signal={group.current[key]} stats={group.current} />
              </td>
              <td>
                {delta === null ? (
                  <>
                    <span className="muted" aria-label="Change unavailable">
                      —
                    </span>
                    {group.comparison.status === 'comparable' && missing.length > 0 && (
                      <small>No known {missing.join(' or ')} signal</small>
                    )}
                  </>
                ) : (
                  changeFormat.format(delta) + ' pp'
                )}
              </td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

function RunLinks({ label, stats, base }: { label: string; stats: CohortStats; base: string }) {
  return (
    <div>
      <h4>{label}</h4>
      <p>
        {stats.returned} returned · {stats.noAnswer} without an answer
      </p>
      {!stats.evidence.length && stats.samples > 0 && <small>No more samples in this window</small>}
      <ul>
        {stats.evidence.map((sample) => (
          <li key={JSON.stringify([sample.runId, sample.observedAt, sample.state])}>
            <Link href={base + '/runs/' + encodeURIComponent(sample.runId)}>
              {timeFormat.format(new Date(sample.observedAt))} UTC · {sample.runId.slice(0, 8)}
            </Link>
            <small>
              {sample.dateSource === 'captured' ? 'Capture time' : 'Run time'} ·{' '}
              {sample.state === 'returned' ? 'Answer returned' : 'No answer'}
            </small>
          </li>
        ))}
      </ul>
    </div>
  );
}

export function groupKey(group: CohortGroup) {
  return JSON.stringify([
    group.providerId,
    group.series,
    group.prompt,
    group.engine,
    group.model,
    group.method,
    group.market,
    group.language
  ]);
}

function EvidencePages({ group, base, apiPath }: { group: CohortGroup; base: string; apiPath: string }) {
  const size = 5;
  const [offset, setOffset] = useState(0);
  const pages = useQuery({
    queryKey: ['cohort-evidence', apiPath, offset],
    queryFn: ({ signal }) =>
      research<CohortReport>(
        apiPath + '&evidenceLimit=' + size + '&evidenceOffset=' + offset,
        'GET',
        undefined,
        undefined,
        signal
      ),
    enabled: offset > 0
  });
  const selected = offset === 0 ? group : pages.data?.groups.find((item) => groupKey(item) === groupKey(group));
  const total = Math.max(group.baseline.samples, group.current.samples);
  return (
    <details className={styles.evidence}>
      <summary>Run evidence</summary>
      <p className={styles.series}>
        Research series <code>{group.series}</code>
      </p>
      {offset > 0 && pages.isLoading && <p role="status">Loading older evidence…</p>}
      {offset > 0 && <ErrorMessage error={pages.error} />}
      {offset > 0 && pages.isError && (
        <button type="button" onClick={() => pages.refetch()}>
          Retry evidence
        </button>
      )}
      {selected && (
        <div className={styles.runs}>
          <RunLinks label="Baseline" stats={selected.baseline} base={base} />
          <RunLinks label="Current" stats={selected.current} base={base} />
        </div>
      )}
      {offset > 0 && pages.isSuccess && !selected && (
        <p>Research changed while this report was open. Reload the comparison to see the updated group.</p>
      )}
      {total > size && (
        <nav className={styles.pager} aria-label="Evidence pages">
          <button type="button" disabled={offset === 0} onClick={() => setOffset(Math.max(0, offset - size))}>
            Newer evidence
          </button>
          <span>
            Page {Math.floor(offset / size) + 1} of {Math.ceil(total / size)}
          </span>
          <button type="button" disabled={offset + size >= total} onClick={() => setOffset(offset + size)}>
            Older evidence
          </button>
        </nav>
      )}
    </details>
  );
}

export function PromptGroup({ group, base, apiPath }: { group: CohortGroup; base: string; apiPath: string }) {
  const context = [
    ['Engine', group.engine],
    ['Model', group.model],
    ['Collection method', group.method],
    ['Market', group.market],
    ['Language', group.language],
    ['Provider', group.providerId]
  ];
  return (
    <article className={styles.group}>
      <div className={styles.prompt}>
        <h3>{group.prompt || 'Prompt unrecorded'}</h3>
        <span>{statuses[group.comparison.status]}</span>
      </div>
      <dl className={styles.context}>
        {context.map(([name, value]) => (
          <div key={name}>
            <dt>{name}</dt>
            <dd>{value || 'Unknown'}</dd>
          </div>
        ))}
      </dl>
      <ComparisonTable group={group} />
      <EvidencePages group={group} base={base} apiPath={apiPath} />
    </article>
  );
}

export function WindowTotal({ label, stats }: { label: string; stats: CohortReport['baseline'] }) {
  return (
    <div>
      <h3>{label}</h3>
      <p>
        {dateFormat.format(new Date(stats.from))} – {dateFormat.format(new Date(stats.to))}
      </p>
      <dl className={styles.totals}>
        <div>
          <dt>Samples</dt>
          <dd>{stats.samples}</dd>
        </div>
        <div>
          <dt>Answers returned</dt>
          <dd>{stats.returned}</dd>
        </div>
        <div>
          <dt>No answer returned</dt>
          <dd>{stats.noAnswer}</dd>
        </div>
      </dl>
      <dl className={styles.signals}>
        <div>
          <dt>Brand mentions</dt>
          <dd>
            <Metric signal={stats.mention} stats={stats} />
          </dd>
        </div>
        <div>
          <dt>Site citations</dt>
          <dd>
            <Metric signal={stats.citation} stats={stats} />
          </dd>
        </div>
      </dl>
    </div>
  );
}
