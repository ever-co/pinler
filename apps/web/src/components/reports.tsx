'use client';
import Link from 'next/link';
import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ArrowRight } from 'lucide-react';
import { collectPages, research } from '../lib/client';
import { displayTime, isActive, operationName, type Brief, type Project, type Run, type Schedule } from '../lib/models';
import { Empty, ErrorMessage, ProjectLink, Status } from './shared';
import { Dashboard } from './dashboard';
import { GitHubAccountRow } from './github-account';
import { ConnectionMessage, ProviderRow } from './provider-settings';
import { WritingModels } from './content-writing';
import { CompareRun } from './compare';
import { Evidence, ExportBrief, ExportObservations } from './evidence';
import { useFragmentTarget } from './fragment-target';
import { useProviders } from './research';
import { SiteOwnership } from './site-ownership';

type Props = { project: Project; base: string };
function useRuns(id: string, offset = 0) {
  return useQuery({
    queryKey: ['runs', id, offset],
    queryFn: ({ signal }) =>
      research<Run[]>('projects/' + id + '/runs?limit=20&offset=' + offset, 'GET', undefined, undefined, signal),
    refetchInterval: (q) => (q.state.data?.some((r) => isActive(r.status)) ? 3000 : false)
  });
}
function useSchedules(id: string) {
  return useQuery({
    queryKey: ['schedules', id],
    queryFn: ({ signal }) => collectPages<Schedule>('projects/' + id + '/schedules', signal)
  });
}
function RunRows({ runs, base }: { runs: Run[]; base: string }) {
  return (
    <div className="table-scroll">
      <table>
        <thead>
          <tr>
            <th scope="col">Research</th>
            <th scope="col">Status</th>
            <th scope="col">Started</th>
          </tr>
        </thead>
        <tbody>
          {runs.map((r) => (
            <tr key={r.id}>
              <td>
                <Link className="row-title" href={base + '/runs/' + r.id}>
                  {operationName(r.capability)}
                  <ArrowRight aria-hidden="true" />
                </Link>
                <small>{r.providerId}</small>
              </td>
              <td>
                <Status status={r.status} />
              </td>
              <td className="date">{displayTime(r.createdAt)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function Overview({ project, base }: Props) {
  const runs = useRuns(project.id);
  const schedules = useSchedules(project.id);
  return (
    <div className="stack">
      <Dashboard project={project} base={base} activeSchedules={schedules.data?.filter((s) => s.enabled).length} />
      <section className="panel">
        <div className="panel-title">
          <h2>Recent research</h2>
          <ProjectLink base={base} route="runs">
            View history
          </ProjectLink>
        </div>
        <ErrorMessage error={runs.error || schedules.error} />
        {runs.isPending ? (
          <p role="status">Loading research…</p>
        ) : runs.data?.length ? (
          <RunRows runs={runs.data.slice(0, 6)} base={base} />
        ) : (
          runs.isSuccess && (
            <Empty title="No research runs yet">
              <p>Run a page audit or visibility check for {project.domain}.</p>
              <ProjectLink base={base} route="research">
                Choose research
              </ProjectLink>
            </Empty>
          )
        )}
      </section>
      <SiteOwnership project={project} />
    </div>
  );
}
export function History({ project, base }: Props) {
  const [offset, setOffset] = useState(0);
  const runs = useRuns(project.id, offset);
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>Recorded runs</h2>
        {runs.data && <span className="counter">{runs.data.length}</span>}
      </div>
      <ErrorMessage error={runs.error} />
      {runs.isPending ? (
        <p role="status">Loading history…</p>
      ) : runs.data?.length ? (
        <RunRows runs={runs.data} base={base} />
      ) : (
        runs.isSuccess && (
          <Empty title="No runs recorded">
            <ProjectLink base={base} route="research">
              Start research
            </ProjectLink>
          </Empty>
        )
      )}
      {(offset > 0 || runs.data?.length === 20) && (
        <div className="actions pager">
          <button disabled={offset === 0} onClick={() => setOffset((v) => Math.max(0, v - 20))}>
            Previous
          </button>
          <span>Page {Math.floor(offset / 20) + 1}</span>
          <button disabled={runs.data?.length !== 20} onClick={() => setOffset((v) => v + 20)}>
            Next
          </button>
        </div>
      )}
    </section>
  );
}
export function Result({ project, base, runId }: Props & { runId: string }) {
  const detail = useQuery({
    queryKey: ['run', project.id, runId],
    queryFn: ({ signal }) =>
      research<Run>('projects/' + project.id + '/runs/' + runId, 'GET', undefined, undefined, signal),
    refetchInterval: (q) => (!q.state.error && (!q.state.data || isActive(q.state.data.status)) ? 1500 : false)
  });
  const save = useMutation({
    mutationFn: () => research<Brief>('projects/' + project.id + '/briefs', 'POST', { runId }),
    onSuccess: (brief) => window.location.assign(base + '/briefs#brief-' + encodeURIComponent(brief.id))
  });
  if (detail.error) return <ErrorMessage error={detail.error} />;
  const run = detail.data;
  if (!run) return <p role="status">Loading evidence…</p>;
  return (
    <div className="stack">
      <section className="panel">
        <div className="panel-title">
          <h2>{operationName(run.capability)}</h2>
          <Status status={run.status} />
        </div>
        <dl className="metadata">
          <div>
            <dt>Provider</dt>
            <dd>{run.providerId}</dd>
          </div>
          <div>
            <dt>Started</dt>
            <dd>{displayTime(run.createdAt)}</dd>
          </div>
          <div>
            <dt>Finished</dt>
            <dd>{displayTime(run.completedAt)}</dd>
          </div>
          {run.cost && (
            <div>
              <dt>Reported cost</dt>
              <dd>
                {run.cost.amount} {run.cost.currency}
              </dd>
            </div>
          )}
        </dl>
        <details>
          <summary>Research input</summary>
          <pre>{JSON.stringify(run.input, null, 2)}</pre>
        </details>
        {isActive(run.status) && (
          <p role="status" className="notice">
            Research in progress. Evidence will appear here when collection completes.
          </p>
        )}
        {run.error && (
          <p className="notice error" role="alert">
            {run.error}
          </p>
        )}
        {run.status === 'completed' && (
          <div className="actions">
            <button onClick={() => save.mutate()} disabled={save.isPending}>
              {save.isPending ? 'Preparing…' : 'Prepare brief'}
            </button>
            <ExportObservations run={run} />
          </div>
        )}
        <ErrorMessage error={save.error} />
      </section>
      {run.status === 'completed' && <CompareRun project={project} run={run} />}{' '}
      {run.status === 'completed' && (
        <Evidence
          observations={run.observations}
          recommendations={run.recommendations}
          prefix={'run-' + run.id + '-observation-'}
          source={{ projectId: project.id, runId: run.id }}
        />
      )}
    </div>
  );
}
export function Briefs({ project, base }: Props) {
  const briefs = useQuery({
    queryKey: ['briefs', project.id],
    queryFn: ({ signal }) => collectPages<Brief>('projects/' + project.id + '/briefs', signal)
  });
  if (briefs.error) return <ErrorMessage error={briefs.error} />;
  if (!briefs.data) return <p role="status">Loading briefs…</p>;
  if (!briefs.data.length)
    return (
      <Empty title="No research briefs yet">
        <p>Open a completed run to prepare a brief from its evidence.</p>
        <ProjectLink base={base} route="runs">
          View run history
        </ProjectLink>
      </Empty>
    );
  return (
    <div className="stack">
      {briefs.data.map((b) => (
        <article key={b.id} id={'brief-' + b.id} className="panel">
          <div className="panel-title">
            <h2>{b.title}</h2>
            <ExportBrief brief={b} />
          </div>
          <p className="muted">
            {displayTime(b.createdAt)} ·{' '}
            <ProjectLink base={base} route={'runs/' + b.runId}>
              Source run
            </ProjectLink>
          </p>
          <details>
            <summary>Read brief</summary>
            <Evidence
              observations={b.observations}
              recommendations={b.recommendations}
              prefix={'brief-' + b.id + '-observation-'}
            />
          </details>
        </article>
      ))}
    </div>
  );
}
export function Schedules({ project, base }: Props) {
  const items = useSchedules(project.id);
  const client = useQueryClient();
  const toggle = useMutation({
    mutationFn: (s: Schedule) =>
      research<Schedule>('projects/' + project.id + '/schedules/' + s.id, 'PATCH', { enabled: !s.enabled }),
    onSuccess: () => client.invalidateQueries({ queryKey: ['schedules', project.id] })
  });
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>Recurring checks</h2>
      </div>
      <ErrorMessage error={items.error || toggle.error} />
      {items.isPending ? (
        <p role="status">Loading schedules…</p>
      ) : items.data?.length ? (
        <div className="table-scroll">
          <table>
            <thead>
              <tr>
                <th>Operation</th>
                <th>Interval</th>
                <th>Next check</th>
                <th>State</th>
              </tr>
            </thead>
            <tbody>
              {items.data.map((s) => (
                <tr key={s.id}>
                  <td>
                    {operationName(s.capability)}
                    <small>{s.providerId}</small>
                  </td>
                  <td>{s.intervalMinutes.toLocaleString()} min</td>
                  <td>{s.enabled ? displayTime(s.nextRunAt) : 'Paused'}</td>
                  <td>
                    <button disabled={toggle.isPending} onClick={() => toggle.mutate(s)}>
                      {s.enabled ? 'Pause' : 'Resume'}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        items.isSuccess && (
          <Empty title="No scheduled checks">
            <p>Choose a research operation and set its frequency.</p>
            <ProjectLink base={base} route="research">
              Set up a check
            </ProjectLink>
          </Empty>
        )
      )}
    </section>
  );
}
export function Providers() {
  const providers = useProviders();
  useFragmentTarget('provider-', providers.data);
  const usage = useQuery({
    queryKey: ['usage'],
    queryFn: ({ signal }) =>
      research<{ month: string; meteredRuns: number; reservedUnits: number; limit: number | null; remaining: number | null }>(
        'usage',
        'GET',
        undefined,
        undefined,
        signal
      )
  });
  return (
    <>
    <section className="panel">
      <div className="panel-title">
        <h2>Provider capabilities</h2>
      </div>
      <ErrorMessage error={providers.error || usage.error} />
      {usage.data && (
        <dl className="metadata usage">
          <div>
            <dt>Metered runs · {usage.data.month} UTC</dt>
            <dd>{usage.data.meteredRuns}</dd>
          </div>
          <div>
            <dt>Reserved budget units</dt>
            <dd>{usage.data.reservedUnits ?? usage.data.meteredRuns}</dd>
          </div>
          <div>
            <dt>Monthly unit limit</dt>
            <dd>{usage.data.limit ?? 'Uncapped'}</dd>
          </div>
          {usage.data.remaining !== null && (
            <div>
              <dt>Remaining budget units</dt>
              <dd>{usage.data.remaining}</dd>
            </div>
          )}
        </dl>
      )}
      {providers.isPending && <p role="status">Loading providers…</p>}
      <ConnectionMessage />
      <div className="provider-list">
        {providers.data?.map((p) => (
          <ProviderRow key={p.id} provider={p} />
        ))}
        <GitHubAccountRow />
      </div>
    </section>
    <WritingModels />
    </>
  );
}
