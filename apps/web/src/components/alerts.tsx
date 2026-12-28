'use client';
import { useState, type FormEvent } from 'react';
import Link from 'next/link';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { alertHeadline, alertSource, linksToSubmissions, opensMentions } from '../lib/alerts';
import { research } from '../lib/client';
import { ErrorMessage } from './shared';
import style from './alerts.module.css';

const triggerLabels = {
  'run-failed': 'Failed check',
  'rank-changed': 'Organic rank change',
  'listing-removed': 'Listing removed',
  'outreach-needs-you': 'Reply needs you',
  'pitch-drafted': 'Draft ready',
  'mention-live': 'Mention live',
  'mention-removed': 'Mention removed',
  'submissions-weekly': 'Weekly submissions summary',
} as const;
type Trigger = keyof typeof triggerLabels;
type Sink = { id: string; name: string; external: boolean };
type Rule = { id: string; trigger: Trigger; sinkId: string; enabled: boolean };
type InboxEntry = {
  id: string;
  runId: string;
  baselineRunId: string | null;
  trigger: Trigger;
  sinkId: string;
  previousPosition: number | null;
  currentPosition: number | null;
  observedAt: string;
  providerId: string;
  capability: string;
  scheduleId: string | null;
  readAt: string | null;
  delivery: string;
  attempts: number;
};

export function Alerts({ projectId, base }: { projectId: string; base: string }) {
  const api = 'projects/' + encodeURIComponent(projectId);
  const client = useQueryClient();
  const [offset, setOffset] = useState(0);
  const [trigger, setTrigger] = useState<Trigger>('run-failed');
  const [sink, setSink] = useState('inbox');
  const rules = useQuery({
    queryKey: ['alert-rules', projectId],
    queryFn: ({ signal }) => research<Rule[]>(api + '/alert-rules', 'GET', undefined, undefined, signal),
  });
  const sinks = useQuery({
    queryKey: ['alert-sinks', projectId],
    queryFn: ({ signal }) => research<Sink[]>(api + '/alert-sinks', 'GET', undefined, undefined, signal),
  });
  const inbox = useQuery({
    queryKey: ['research-alerts', projectId, offset],
    refetchInterval: 10_000,
    queryFn: ({ signal }) =>
      research<InboxEntry[]>(api + '/alerts?limit=21&offset=' + offset, 'GET', undefined, undefined, signal),
  });
  const change = useMutation({
    mutationFn: ({ route, body }: { route: string; body: unknown }) => research(api + route, 'POST', body),
    onSuccess: async () => {
      await Promise.all([
        client.invalidateQueries({ queryKey: ['alert-rules', projectId] }),
        client.invalidateQueries({ queryKey: ['research-alerts', projectId] }),
      ]);
    },
  });
  const send = (route: string, body: unknown = {}) => change.mutate({ route, body });
  const sinkName = (id: string) => sinks.data?.find((item) => item.id === id)?.name ?? id;
  const existing = rules.data?.find((rule) => rule.trigger === trigger && rule.sinkId === sink);
  function subscribe(event: FormEvent) {
    event.preventDefault();
    if (existing) send('/alert-rules/' + existing.id + '/state', { enabled: true });
    else send('/alert-rules', { trigger, sinkId: sink });
  }
  return (
    <div className={style.stack}>
      <ErrorMessage error={rules.error ?? sinks.error ?? inbox.error ?? change.error} />
      <section className="panel" aria-labelledby="inbox-title">
        <div className="panel-title">
          <h2 id="inbox-title">Project inbox</h2>
        </div>
        {inbox.isLoading && (
          <p className={style.note} role="status">
            Loading alerts…
          </p>
        )}
        {inbox.isSuccess && inbox.data.length === 0 && (
          <p className={style.note}>
            {offset ? 'No further alerts.' : 'No alerts yet.'}
          </p>
        )}
        <ul className={style.entries}>
          {inbox.data?.slice(0, 20).map((alert) => (
            <li key={alert.id} className={style.entry}>
              <div>
                <div className={style.headline}>
                  <h3>{alertHeadline(alert)}</h3>
                  {!alert.readAt && <span className={style.unread}>Unread</span>}
                </div>
                <p>
                  {alertSource(alert)} ·{' '}
                  <time dateTime={alert.observedAt}>{new Date(alert.observedAt).toLocaleString()}</time>
                  {alert.sinkId !== 'inbox' && (
                    <>
                      {' '}
                      · {sinkName(alert.sinkId)} · {alert.delivery} ({alert.attempts} attempts)
                    </>
                  )}
                </p>
                <div className={style.links}>
                  <Link href={base + '/runs/' + alert.runId}>Run evidence</Link>
                  {linksToSubmissions(alert.trigger) && <Link href={base + '/submissions'}>Submissions</Link>}
                  {opensMentions(alert.trigger) && <Link href={base + '/mentions'}>Mentions</Link>}
                  {alert.baselineRunId && (
                    <Link href={base + '/runs/' + alert.baselineRunId}>Previous run</Link>
                  )}
                </div>
              </div>
              <div className={style.controls}>
                {!alert.readAt && (
                  <button
                    type="button"
                    className="quiet"
                    disabled={change.isPending}
                    onClick={() => send('/alerts/' + alert.id + '/read')}
                  >
                    Mark read
                  </button>
                )}
                {['failed', 'suppressed'].includes(alert.delivery) && (
                  <button
                    type="button"
                    className="quiet"
                    disabled={change.isPending}
                    onClick={() => send('/alerts/' + alert.id + '/retry')}
                  >
                    Retry delivery
                  </button>
                )}
              </div>
            </li>
          ))}
        </ul>
        {(offset > 0 || (inbox.data?.length ?? 0) > 20) && (
          <div className={style.links}>
            <button className="quiet" disabled={offset === 0} onClick={() => setOffset(offset - 20)}>
              Previous
            </button>
            <button
              className="quiet"
              disabled={(inbox.data?.length ?? 0) <= 20}
              onClick={() => setOffset(offset + 20)}
            >
              Next
            </button>
          </div>
        )}
      </section>
      <section className="panel" aria-labelledby="rules-title">
        <div className="panel-title">
          <h2 id="rules-title">Alert rules</h2>
        </div>
        <form className={style.form} onSubmit={subscribe}>
          <label>
            Alert condition
            <select value={trigger} onChange={(e) => setTrigger(e.target.value as Trigger)}>
              {Object.entries(triggerLabels).map(([value, label]) => (
                <option key={value} value={value}>
                  {label}
                </option>
              ))}
            </select>
          </label>
          <label>
            Deliver to
            <select value={sink} onChange={(e) => setSink(e.target.value)}>
              {(sinks.data ?? []).map((s) => (
                <option key={s.id} value={s.id}>
                  {s.name}
                </option>
              ))}
            </select>
          </label>
          <button
            className="primary"
            disabled={change.isPending || !sinks.isSuccess || !rules.isSuccess || existing?.enabled}
          >
            {existing?.enabled ? 'Rule enabled' : 'Enable rule'}
          </button>
        </form>
        {sink !== 'inbox' && (
          <p className={style.note}>
            This destination receives project and run identifiers, event date and measured positions.
          </p>
        )}
        {trigger === 'listing-removed' && (
          <p className={style.note}>
            Raised when a listing check finds a listed product gone from its destination.
          </p>
        )}
        {trigger === 'outreach-needs-you' && (
          <p className={style.note}>
            Raised when an agent records a reply that asks for money, a paid placement, a link back or a guest post.
          </p>
        )}
        {trigger === 'pitch-drafted' && (
          <p className={style.note}>
            Raised when an agent or Pinler writes a draft someone else wrote last, once per hand-over.
          </p>
        )}
        {trigger === 'mention-live' && (
          <p className={style.note}>
            Raised when Pinler's daily read of an agreed thread's page finds the product named there.
          </p>
        )}
        {trigger === 'mention-removed' && (
          <p className={style.note}>
            Raised when Pinler's daily read of a live mention's page finds the product gone.
          </p>
        )}
        {trigger === 'submissions-weekly' && (
          <p className={style.note}>
            Comes once a week when entries changed state, with each entry and its new state in the run evidence.
          </p>
        )}
        {trigger === 'rank-changed' && (
          <p className={style.note}>
            A change requires two distinct, dated numeric positions in the same search context.
          </p>
        )}
        {rules.data && rules.data.length > 0 && (
          <ul className={style.entries}>
            {rules.data.map((rule) => (
              <li key={rule.id} className={style.entry}>
                <div>
                  <h3>{triggerLabels[rule.trigger]}</h3>
                  <p>
                    {sinkName(rule.sinkId)} · {rule.enabled ? 'Enabled' : 'Paused'}
                  </p>
                </div>
                <button
                  className="quiet"
                  type="button"
                  disabled={change.isPending}
                  onClick={() => send('/alert-rules/' + rule.id + '/state', { enabled: !rule.enabled })}
                >
                  {rule.enabled ? 'Pause' : 'Resume'}
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}
