'use client';
import { useState } from 'react';
import { useRouter } from 'next/navigation';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { collectPages, research } from '../lib/client';
import { displayTime, operationName, type Project, type Run } from '../lib/models';
import { Empty, ErrorMessage, ProjectLink } from './shared';
import { ResearchPacks } from './research-packs';

interface Item {
  id: string;
  name: string;
  kind: string;
  providerId: string;
  capability: string;
  input: Record<string, unknown>;
  sourceRunId?: string | null;
  sourceObservation?: number | null;
}
type Priority = 'high' | 'medium' | 'low';
type ActionStatus = 'open' | 'in_progress' | 'implemented' | 'verified' | 'dismissed';
interface Action {
  id: string;
  title: string;
  reason: string;
  runId: string;
  evidence: number[];
  priority: Priority;
  status: ActionStatus;
  owner: string | null;
  externalRef: string | null;
  verificationRunId: string | null;
}
type Props = { project: Project; base: string };

export function Watchlist({ project, base }: Props) {
  const client = useQueryClient();
  const router = useRouter();
  const path = 'projects/' + project.id + '/watchlist';
  const items = useQuery({
    queryKey: ['watchlist', project.id],
    queryFn: ({ signal }) => collectPages<Item>(path, signal)
  });
  const execute = useMutation({
    mutationFn: (id: string) => research<Run>(path + '/' + id + '/runs', 'POST', {}, crypto.randomUUID()),
    onSuccess: (r) => {
      void client.invalidateQueries({ queryKey: ['runs', project.id] });
      router.push(base + '/runs/' + r.id);
    }
  });
  const schedule = useMutation({
    mutationFn: (input: { id: string; intervalMinutes: number }) =>
      research(path + '/' + input.id + '/schedules', 'POST', { intervalMinutes: input.intervalMinutes }),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: ['schedules', project.id] });
      router.push(base + '/schedules');
    }
  });
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>Saved research</h2>
        <ProjectLink base={base} route="research">
          Add item
        </ProjectLink>
      </div>
      <ResearchPacks key={project.id} project={project} />
      <ErrorMessage error={items.error || execute.error || schedule.error} />
      {items.isPending && <p role="status">Loading watchlist…</p>}
      {items.data?.length === 0 && (
        <Empty title="No saved research">
          <p>Save a keyword, buyer question, or page from research setup to repeat its measurement.</p>
        </Empty>
      )}
      <div className="provider-list">
        {items.data?.map((item) => (
          <article className="plan-item" key={item.id} id={'watch-' + item.id}>
            <div>
              <h3>{item.name}</h3>
              <p>
                {item.kind} · {operationName(item.capability)} · {item.providerId}
              </p>
              {item.sourceRunId && item.sourceObservation != null && <>
                <p>{typeof item.input.country === 'string' ? item.input.country : project.market} · {project.language}
                  {typeof item.input.locationCode === 'number' && <> · Location {item.input.locationCode}</>}
                  {typeof item.input.device === 'string' && <> · {item.input.device}</>}
                </p>
                <ProjectLink base={base} route={'runs/' + item.sourceRunId + '#run-' + item.sourceRunId + '-observation-' + item.sourceObservation}>
                  Source keyword
                </ProjectLink>
              </>}
            </div>
            <div className="actions">
              <button disabled={execute.isPending || schedule.isPending} onClick={() => execute.mutate(item.id)}>
                Run now
              </button>
              <details>
                <summary>Set schedule</summary>
                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    schedule.mutate({
                      id: item.id,
                      intervalMinutes: Number(new FormData(e.currentTarget).get('interval'))
                    });
                  }}
                >
                  <label>
                    Check every
                    <select name="interval" defaultValue="1440">
                      <option value="60">Hour</option>
                      <option value="1440">Day</option>
                      <option value="10080">Week</option>
                    </select>
                  </label>
                  <button disabled={execute.isPending || schedule.isPending}>Create schedule</button>
                </form>
              </details>
            </div>
          </article>
        ))}
      </div>
    </section>
  );
}

const statuses: ActionStatus[] = ['open', 'in_progress', 'implemented', 'verified', 'dismissed'];
const priorities: Priority[] = ['high', 'medium', 'low'];
export function Actions({ project, base }: Props) {
  const [filter, setFilter] = useState('');
  const items = useQuery({
    queryKey: ['actions', project.id],
    queryFn: ({ signal }) => collectPages<Action>('projects/' + project.id + '/actions', signal)
  });
  const sorted = items.data
    ?.filter((a) => !filter || a.status === filter)
    .sort((a, b) => priorities.indexOf(a.priority) - priorities.indexOf(b.priority));
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>Recommended actions</h2>
        <label className="inline-select">
          Status
          <select value={filter} onChange={(e) => setFilter(e.target.value)}>
            <option value="">All statuses</option>
            {statuses.map((s) => (
              <option key={s} value={s}>
                {s.replace('_', ' ')}
              </option>
            ))}
          </select>
        </label>
      </div>
      <ErrorMessage error={items.error} />
      {items.isPending && <p role="status">Loading actions…</p>}
      {sorted?.length === 0 && (
        <Empty title={filter ? 'No actions with this status' : 'No recommendations yet'}>
          <p>Actions appear when completed research identifies an opportunity.</p>
        </Empty>
      )}
      {sorted?.map((item) => (
        <ActionCard key={item.id} item={item} project={project} base={base} />
      ))}
    </section>
  );
}
function ActionCard({ item, project, base }: Props & { item: Action }) {
  const client = useQueryClient();
  const [editing, setEditing] = useState(false);
  const [status, setStatus] = useState(item.status);
  const run = useQuery({
    queryKey: ['run', project.id, item.runId],
    enabled: editing && status === 'verified',
    queryFn: ({ signal }) =>
      research<Run>('projects/' + project.id + '/runs/' + item.runId, 'GET', undefined, undefined, signal)
  });
  const checks = useQuery({
    queryKey: ['series', project.id, run.data?.series],
    enabled: editing && status === 'verified' && !!run.data?.series,
    queryFn: ({ signal }) =>
      collectPages<Run>('projects/' + project.id + '/runs?series=' + encodeURIComponent(run.data!.series), signal)
  });
  const update = useMutation({
    mutationFn: (form: FormData) =>
      research<Action>('projects/' + project.id + '/actions/' + item.id, 'PATCH', {
        priority: form.get('priority'),
        status,
        owner: String(form.get('owner') ?? '').trim() || null,
        externalRef: String(form.get('externalRef') ?? '').trim() || null,
        verificationRunId: status === 'verified' ? form.get('verificationRunId') : null
      }),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: ['actions', project.id] });
      void client.invalidateQueries({ queryKey: ['dashboard', project.id] });
      setEditing(false);
    }
  });
  return (
    <article className="plan-item">
      <div className="obs-header">
        <h3>{item.title}</h3>
        <span className="kind">
          {item.priority} priority · {item.status.replace('_', ' ')}
        </span>
      </div>
      <p>{item.reason}</p>
      <div className="evidence-links">
        {item.evidence.map((i) => (
          <ProjectLink key={i} base={base} route={'runs/' + item.runId + '#run-' + item.runId + '-observation-' + i}>
            Evidence {i + 1}
          </ProjectLink>
        ))}
      </div>
      {item.owner && <p>Owner · {item.owner}</p>}
      {item.externalRef && <p>Work reference · {item.externalRef}</p>}
      {item.verificationRunId && (
        <ProjectLink base={base} route={'runs/' + item.verificationRunId}>
          Verification run
        </ProjectLink>
      )}
      <div className="actions">
        <button
          onClick={() => {
            setStatus(item.status);
            setEditing(!editing);
          }}
        >
          {editing ? 'Cancel' : 'Update action'}
        </button>
      </div>
      {editing && (
        <form
          className="action-form"
          onSubmit={(e) => {
            e.preventDefault();
            update.mutate(new FormData(e.currentTarget));
          }}
        >
          <div className="form-row">
            <label>
              Priority
              <select name="priority" defaultValue={item.priority}>
                {priorities.map((p) => (
                  <option key={p}>{p}</option>
                ))}
              </select>
            </label>
            <label>
              Status
              <select value={status} onChange={(e) => setStatus(e.target.value as ActionStatus)}>
                {statuses.map((s) => (
                  <option value={s} key={s}>
                    {s.replace('_', ' ')}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <div className="form-row">
            <label>
              Owner
              <input name="owner" defaultValue={item.owner ?? ''} />
            </label>
            <label>
              Work reference
              <input name="externalRef" defaultValue={item.externalRef ?? ''} />
            </label>
          </div>
          {status === 'verified' && (
            <label>
              Verification run
              <select required name="verificationRunId" defaultValue={item.verificationRunId ?? ''}>
                <option value="">Select a later completed measurement</option>
                {checks.data
                  ?.filter(
                    (r) => r.id !== item.runId && r.status === 'completed' && r.createdAt > (run.data?.createdAt ?? '')
                  )
                  .map((r) => (
                    <option value={r.id} key={r.id}>
                      {displayTime(r.createdAt)} · {r.id.slice(0, 8)}
                    </option>
                  ))}
              </select>
            </label>
          )}
          <ErrorMessage error={update.error || run.error || checks.error} />
          <button className="primary" disabled={update.isPending}>
            Save action
          </button>
        </form>
      )}
    </article>
  );
}
