'use client';
import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { Project } from '../lib/models';
import { displayDate, reportShareLink, type IssuedReportShare, type ReportShare } from '../lib/submissions';
import { IssuedToken } from './issued-token';
import { ErrorMessage } from './shared';
import styles from './submissions.module.css';

const lifetimes = [
  { hours: 24, label: '1 day' },
  { hours: 168, label: '7 days' },
  { hours: 720, label: '30 days' },
];

export function ShareReport({ project }: { project: Project }) {
  const client = useQueryClient();
  const path = 'projects/' + project.id + '/submissions/report/share';
  const [issued, setIssued] = useState<IssuedReportShare | null>(null);
  const status = useQuery({
    queryKey: ['submission-report-share', project.id],
    queryFn: ({ signal }) => research<ReportShare>(path, 'GET', undefined, undefined, signal)
  });
  const refresh = () => client.invalidateQueries({ queryKey: ['submission-report-share', project.id] });
  const create = useMutation({
    mutationFn: (hours: number) => research<IssuedReportShare>(path, 'POST', { hours }),
    onSuccess: async link => {
      setIssued(link);
      await refresh();
    }
  });
  const stop = useMutation({
    mutationFn: () => research<ReportShare>(path, 'DELETE'),
    onSuccess: async () => {
      setIssued(null);
      await refresh();
    }
  });
  const live = status.data?.shared ?? false;
  const unseen = live && !issued;
  let createLabel = 'Create link';
  if (live) createLabel = 'Create a new link';
  return (
    <div className={styles.draft + ' ' + styles.share}>
      <p className="muted">
        Someone outside the workspace, such as a client, can read this report from a link: the product&apos;s name and
        summary, the figures read on its site and the table below, nothing else.
      </p>
      <ErrorMessage error={status.error ?? create.error ?? stop.error} />
      {status.isPending && <p role="status">Checking the current link…</p>}
      {issued && (
        <IssuedToken className={styles.record} label="Shared link"
          value={reportShareLink(window.location.origin, project.id, issued.token)} />
      )}
      {issued && (
        <p className="muted">
          It works until {displayDate(issued.expiresAt)}. Pinler shows the link only now, so copy it before you leave.
        </p>
      )}
      {unseen && status.data?.expiresAt && (
        <p className="muted">
          A link works until {displayDate(status.data.expiresAt)}. A new link stops it and gives you one to copy.
        </p>
      )}
      <form className={styles.record} onSubmit={event => {
        event.preventDefault();
        create.mutate(Number(new FormData(event.currentTarget).get('hours')));
      }}>
        <label>
          Link works for
          <select name="hours" defaultValue={168}>
            {lifetimes.map(item => <option key={item.hours} value={item.hours}>{item.label}</option>)}
          </select>
        </label>
        <button disabled={create.isPending}>{createLabel}</button>
        {live && (
          <button type="button" disabled={stop.isPending} onClick={() => stop.mutate()}>
            Stop sharing
          </button>
        )}
      </form>
    </div>
  );
}
