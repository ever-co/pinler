'use client';
import { useRef, useState, type FormEvent, type ReactNode } from 'react';
import Link from 'next/link';
import { useSearchParams } from 'next/navigation';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ApiError, research } from '../lib/client';
import { openView, savedPath, type Report, type ReportFilters, type SavedView } from '../lib/saved-views';
import { Empty, ErrorMessage } from './shared';
import style from './saved-views.module.css';

export function SavedReport({
  projectId,
  base,
  report,
  children
}: {
  projectId: string;
  base: string;
  report: Report;
  children: (view?: SavedView) => ReactNode;
}) {
  const id = useSearchParams().get('view');
  const query = useQuery({
    queryKey: ['saved-view', projectId, id],
    enabled: !!id,
    queryFn: ({ signal }) =>
      research<SavedView>(savedPath(projectId) + '/' + encodeURIComponent(id!), 'GET', undefined, undefined, signal)
  });
  if (!id) return children();
  if (query.error)
    return (
      <>
        <ErrorMessage error={query.error} />
        <Link href={base + '/saved-views'}>Back to saved views</Link>
      </>
    );
  if (!query.data) return <p role="status">Opening saved report…</p>;
  if (query.data.report !== report)
    return (
      <Empty title="This view belongs to another report">
        <Link href={openView(base, query.data)}>Open the saved report</Link>
      </Empty>
    );
  return children(query.data);
}

export function SaveReportView({
  projectId,
  base,
  report,
  filters,
  view
}: {
  projectId: string;
  base: string;
  report: Report;
  filters: ReportFilters;
  view?: SavedView;
}) {
  const client = useQueryClient();
  const [name, setName] = useState(view?.name ?? '');
  const [revision, setRevision] = useState(view?.revision);
  const requestKey = useRef<{ signature: string; key: string } | null>(null);
  const mutation = useMutation({
    mutationFn: (mode: 'create' | 'update') => {
      const values = { name: name.trim(), report, filters };
      if (mode === 'update' && view)
        return research<SavedView>(savedPath(projectId) + '/' + view.id, 'PATCH', {
          ...values,
          revision
        });
      const signature = JSON.stringify(values);
      if (requestKey.current?.signature !== signature) requestKey.current = { signature, key: crypto.randomUUID() };
      return research<SavedView>(savedPath(projectId), 'POST', values, requestKey.current.key);
    },
    onSuccess: (saved) => {
      if (saved.id === view?.id) setRevision(saved.revision);
      client.setQueryData(['saved-view', projectId, saved.id], saved);
      void client.invalidateQueries({ queryKey: ['saved-views', projectId] });
    }
  });
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    mutation.mutate(view ? 'update' : 'create');
  }
  return (
    <details className={'panel ' + style.capture}>
      <summary>{view ? 'Saved view · ' + view.name : 'Save this view'}</summary>
      <form onSubmit={submit} className={style.form}>
        <label>
          View name
          <input value={name} onChange={(e) => setName(e.target.value)} required maxLength={120} />
        </label>
        <button className="primary" type="submit" disabled={mutation.isPending || !name.trim()}>
          {view ? 'Update saved view' : 'Save view'}
        </button>
        {view && (
          <button type="button" disabled={mutation.isPending || !name.trim()} onClick={() => mutation.mutate('create')}>
            Save as new
          </button>
        )}
      </form>
      <ErrorMessage error={mutation.error} />
      {mutation.error instanceof ApiError && mutation.error.status === 409 && view && (
        <a href={openView(base, view)}>Reload saved view</a>
      )}
      {mutation.data && (
        <p role="status">
          Saved {mutation.data.name}. <Link href={openView(base, mutation.data)}>Open saved report</Link>
        </p>
      )}
      <Link href={base + '/saved-views'}>Manage saved views</Link>
    </details>
  );
}
