'use client';
import { useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { collectPages, research } from '../lib/client';
import { displayTime, type Project, type Run, type Observation } from '../lib/models';
import { ErrorMessage, Source } from './shared';

interface DiffRow {
  key: string;
  observation: Observation;
  before: Array<Observation['value']>;
  after: Array<Observation['value']>;
}
function diffRows(previous: Observation[], current: Observation[]): DiffRow[] {
  const groups = new Map<string, DiffRow>();
  function collect(observations: Observation[], side: 'before' | 'after') {
    for (const observation of observations) {
      const key = JSON.stringify([observation.kind, observation.label, observation.url ?? null]);
      const entry = groups.get(key) ?? { key, observation, before: [], after: [] };
      entry[side].push(observation.value);
      groups.set(key, entry);
    }
  }
  collect(previous, 'before');
  collect(current, 'after');
  return [...groups.values()].filter((r) => JSON.stringify(r.before) !== JSON.stringify(r.after));
}
const displayValues = (values: Array<Observation['value']>) =>
  values.length ? values.map((v) => (v === null ? 'Unavailable' : String(v))).join(', ') : 'Unobserved';

export function CompareRun({ project, run }: { project: Project; run: Run }) {
  const [open, setOpen] = useState(false);
  const [baseline, setBaseline] = useState('');
  const candidates = useQuery({
    queryKey: ['series', project.id, run.series],
    enabled: open && !!run.series,
    queryFn: ({ signal }) =>
      collectPages<Run>('projects/' + project.id + '/runs?series=' + encodeURIComponent(run.series), signal)
  });
  const comparison = useQuery({
    queryKey: ['comparison', project.id, run.id, baseline],
    enabled: !!baseline,
    queryFn: ({ signal }) =>
      research<{ baseline: Run; current: Run }>(
        'projects/' + project.id + '/runs/' + run.id + '/compare/' + baseline,
        'GET',
        undefined,
        undefined,
        signal
      )
  });
  const earlier = candidates.data?.filter(
    (r) => r.id !== run.id && r.status === 'completed' && r.createdAt <= run.createdAt
  );
  const rows = comparison.data
    ? diffRows(comparison.data.baseline.observations, comparison.data.current.observations)
    : [];
  return (
    <section className="panel">
      <h2>Baseline comparison</h2>
      <details onToggle={(e) => setOpen(e.currentTarget.open)}>
        <summary>Compare with an earlier run</summary>
        <ErrorMessage error={candidates.error || comparison.error} />
        {candidates.isLoading ? (
          <p role="status">Finding comparable runs…</p>
        ) : earlier?.length ? (
          <label className="filter-label">
            Baseline
            <select value={baseline} onChange={(e) => setBaseline(e.target.value)}>
              <option value="">Select a run</option>
              {earlier.map((r) => (
                <option key={r.id} value={r.id}>
                  {displayTime(r.createdAt)} · {r.id.slice(0, 8)}
                </option>
              ))}
            </select>
          </label>
        ) : (
          candidates.isSuccess && <p className="muted">No earlier completed run uses these research settings.</p>
        )}
        {comparison.isFetching && <p role="status">Comparing observations…</p>}
        {comparison.data &&
          (rows.length ? (
            <div className="table-scroll">
              <table>
                <thead>
                  <tr>
                    <th>Changed observation</th>
                    <th>Baseline</th>
                    <th>Current</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map((r) => (
                    <tr key={r.key}>
                      <td>
                        {r.observation.label}
                        <small>
                          {r.observation.kind} <Source raw={r.observation.url} />
                        </small>
                      </td>
                      <td className="compare-value">{displayValues(r.before)}</td>
                      <td className="compare-value">{displayValues(r.after)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          ) : (
            <p className="muted">Observed values match the selected baseline.</p>
          ))}
      </details>
    </section>
  );
}
