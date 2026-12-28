'use client';
import { useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { Project } from '../lib/models';
import { ErrorMessage, ProjectLink } from './shared';
import { rankLabel, rankEvidencePath, type DashboardRank } from '../lib/rank-evidence';
import type { SiteAuthority } from '../lib/authority';
import { SiteAuthorityPanel } from './site-authority';

interface Totals {
  runCounts: Record<'queued' | 'running' | 'completed' | 'failed', number>;
  answerCoverage: {
    providerId: string;
    engine: string | null;
    method: string | null;
    samples: number;
    noAnswer: number;
    mentionKnown: number;
    mentioned: number;
    citationKnown: number;
    cited: number;
  }[];
  organicRanks: DashboardRank[];
  citationSources: { host: string; citations: number }[];
  recommendationCounts: Record<string, number>;
  authority?: SiteAuthority | null;
}
function Share({ observed, known }: { observed: number; known: number }) {
  if (!known) return <span className="muted">Unknown</span>;
  return (
    <span className="share">
      <span>
        {observed} / {known}
      </span>
      <span className="share-track" aria-hidden="true">
        <i style={{ width: (100 * observed) / known + '%' }} />
      </span>
    </span>
  );
}
export function Dashboard({
  project,
  base,
  activeSchedules
}: {
  project: Project;
  base: string;
  activeSchedules?: number;
}) {
  const [days, setDays] = useState(30);
  const metrics = useQuery({
    queryKey: ['dashboard', project.id, days],
    queryFn: ({ signal }) =>
      research<Totals>('projects/' + project.id + '/dashboard?days=' + days, 'GET', undefined, undefined, signal),
    staleTime: 0
  });
  const data = metrics.data;
  const total = data ? Object.values(data.runCounts).reduce((a, b) => a + b, 0) : undefined;
  return (
    <>
      <div className="period-picker">
        <label>
          Reporting period
          <select value={days} onChange={(e) => setDays(Number(e.target.value))}>
            <option value="7">Last 7 days</option>
            <option value="30">Last 30 days</option>
            <option value="90">Last 90 days</option>
          </select>
        </label>
      </div>
      <section className="summary-band">
        <div>
          <span>Research runs</span>
          <strong>{total ?? '—'}</strong>
        </div>
        <div>
          <span>Completed</span>
          <strong>{data?.runCounts.completed ?? '—'}</strong>
        </div>
        <div>
          <span>Active schedules</span>
          <strong>{activeSchedules ?? '—'}</strong>
        </div>
        <div>
          <span>Open actions</span>
          <strong>{data?.recommendationCounts.open ?? '—'}</strong>
        </div>
      </section>
      <ErrorMessage error={metrics.error} />
      <SiteAuthorityPanel base={base} authority={data?.authority} loading={metrics.isPending} />
      {data && (data.answerCoverage.length > 0 || data.organicRanks.length > 0 || data.citationSources.length > 0) && (
        <section className="panel signals">
          <div className="panel-title">
            <h2>Visibility observations</h2>
            <ProjectLink base={base} route="actions">
              Open action plan
            </ProjectLink>
          </div>
          {data.answerCoverage.length > 0 && (
            <>
              <h3>Answer coverage</h3>
              <p>Shares use samples where the provider reported the signal.</p>
              <div className="table-scroll">
                <table>
                  <thead>
                    <tr>
                      <th>Engine</th>
                      <th>Answers observed</th>
                      <th>No answer returned</th>
                      <th>Brand mentioned</th>
                      <th>Site cited</th>
                    </tr>
                  </thead>
                  <tbody>
                    {data.answerCoverage.map((c) => (
                      <tr key={[c.providerId, c.engine, c.method].join('/')}>
                        <td>
                          {c.engine ?? 'Unknown engine'}
                          <small>
                            {c.providerId} · {c.method ?? 'Unknown method'}
                          </small>
                        </td>
                        <td>{c.samples}</td>
                        <td>{c.noAnswer ?? 0}</td>
                        <td>
                          <Share observed={c.mentioned} known={c.mentionKnown} />
                        </td>
                        <td>
                          <Share observed={c.cited} known={c.citationKnown} />
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </>
          )}
          {data.organicRanks.length > 0 && (
            <>
              <h3>Organic positions</h3>
              <div className="table-scroll">
                <table>
                  <thead>
                    <tr>
                      <th>Keyword</th>
                      <th>Ranked samples</th>
                      <th>Best position</th>
                      <th>Latest position</th>
                    </tr>
                  </thead>
                  <tbody>
                    {data.organicRanks.map((k) => (
                      <tr key={k.providerId + '/' + k.series + '/' + k.keyword}>
                        <td>
                          {k.keyword}
                          <small>{k.providerId}</small>
                        </td>
                        <td>
                          {k.rankedSamples} / {k.samples}
                        </td>
                        <td>{k.bestPosition ?? '—'}</td>
                        <td>{k.latestEvidence
                          ? <ProjectLink base={base} route={rankEvidencePath(k.latestEvidence)}>{rankLabel(k)}</ProjectLink>
                          : rankLabel(k)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </>
          )}
          {data.citationSources.length > 0 && (
            <>
              <h3>Cited domains</h3>
              <div className="table-scroll">
                <table>
                  <thead>
                    <tr>
                      <th>Source</th>
                      <th>Recorded citations</th>
                    </tr>
                  </thead>
                  <tbody>
                    {data.citationSources.map((s) => (
                      <tr key={s.host}>
                        <td>{s.host}</td>
                        <td>{s.citations}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </>
          )}
        </section>
      )}
    </>
  );
}
