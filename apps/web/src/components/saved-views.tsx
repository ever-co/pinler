'use client';
import { useState, type FormEvent } from 'react';
import Link from 'next/link';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ApiError, research } from '../lib/client';
import { openView, reportLabel, savedPath, type SavedView } from '../lib/saved-views';
import { Empty, ErrorMessage } from './shared';
import style from './saved-views.module.css';
function FilterSummary({ view }: { view: SavedView }) {
  const f = view.filters;
  if (view.report === 'answer-cohorts')
    return (
      <p>
        Baseline {f.baselineFrom} – {f.baselineTo} · Current {f.currentFrom} – {f.currentTo} (UTC)
      </p>
    );
  const range =
    f.from && f.to ? f.from + ' – ' + f.to : f.from ? 'From ' + f.from : f.to ? 'Through ' + f.to : 'All run dates';
  return (
    <p>
      {range}
      {(f.from || f.to) && ' (UTC)'}
      {f.baselineId && ' · Baseline selected'}
      {f.currentId && ' · Current audit selected'}
    </p>
  );
}
function ViewRow({ view, projectId, base }: { view: SavedView; projectId: string; base: string }) {
  const client = useQueryClient();
  const [editing, setEditing] = useState(false);
  const [name, setName] = useState(view.name);
  const [editRevision, setEditRevision] = useState(view.revision);
  const update = useMutation({
    mutationFn: (body: { name?: string; archived?: boolean }) =>
      research<SavedView>(savedPath(projectId) + '/' + view.id, 'PATCH', {
        ...body,
        revision: body.name === undefined ? view.revision : editRevision
      }),
    onSuccess: (saved) => {
      client.setQueryData(['saved-view', projectId, view.id], saved);
      void client.invalidateQueries({ queryKey: ['saved-views', projectId] });
      setEditing(false);
    },
    onError: (error) => {
      if (error instanceof ApiError && error.status === 409) {
        setEditing(false);
        void client.invalidateQueries({ queryKey: ['saved-views', projectId] });
      }
    }
  });
  function save(event: FormEvent) {
    event.preventDefault();
    update.mutate({ name: name.trim() });
  }
  return (
    <article className={style.row}>
      <div>
        <h3>{view.name}</h3>
        <small>{reportLabel[view.report]}</small>
      </div>
      <FilterSummary view={view} />
      {editing ? (
        <form onSubmit={save} className={style.form}>
          <label>
            New view name
            <input autoFocus required maxLength={120} value={name} onChange={(e) => setName(e.target.value)} />
          </label>
          <button type="submit" disabled={update.isPending || !name.trim()}>
            Save name
          </button>
          <button type="button" onClick={() => setEditing(false)}>
            Cancel
          </button>
        </form>
      ) : (
        <div className={style.actions}>
          <Link className="button-link" href={openView(base, view)}>
            Open report
          </Link>
          <button
            type="button"
            onClick={() => {
              setName(view.name);
              setEditRevision(view.revision);
              setEditing(true);
            }}
          >
            Rename
          </button>
          <button
            type="button"
            disabled={update.isPending}
            onClick={() => update.mutate({ archived: !view.archivedAt })}
          >
            {view.archivedAt ? 'Restore' : 'Archive'}
          </button>
        </div>
      )}
      <ErrorMessage error={update.error} />
    </article>
  );
}
export function SavedViews({ projectId, base }: { projectId: string; base: string }) {
  const [state, setState] = useState('active');
  const [offset, setOffset] = useState(0);
  const size = 10;
  const list = useQuery({
    queryKey: ['saved-views', projectId, state, offset],
    queryFn: ({ signal }) =>
      research<{ items: SavedView[]; hasMore: boolean }>(
        savedPath(projectId) + '?state=' + state + '&limit=' + size + '&offset=' + offset,
        'GET',
        undefined,
        undefined,
        signal
      )
  });
  return (
    <section className={'panel ' + style.manager}>
      <div className="panel-title">
        <h2>Report library</h2>
        <label>
          Show
          <select
            value={state}
            onChange={(e) => {
              setState(e.target.value);
              setOffset(0);
            }}
          >
            <option value="active">Active views</option>
            <option value="archived">Archived views</option>
          </select>
        </label>
      </div>
      <ErrorMessage error={list.error} />
      {list.isError && (
        <div>
          <button onClick={() => list.refetch()}>Retry saved views</button>
        </div>
      )}
      {list.isLoading && <p role="status">Loading saved views…</p>}
      {list.data && (
        <>
          {!list.data.items.length && (
            <Empty
              title={offset ? 'No views on this page' : state === 'active' ? 'No saved views yet' : 'No archived views'}
            >
              {state === 'active' && !offset && (
                <p>
                  Open <Link href={base + '/answer-cohorts'}>Answer comparisons</Link> or{' '}
                  <Link href={base + '/audit-history'}>Audit history</Link>, choose your settings, then select Save this
                  view.
                </p>
              )}
            </Empty>
          )}
          {list.data.items.map((view) => (
            <ViewRow key={view.id} view={view} base={base} projectId={projectId} />
          ))}
          {(offset > 0 || list.data.hasMore) && (
            <nav aria-label="Saved view pages" className={style.actions}>
              <button disabled={offset === 0} onClick={() => setOffset(offset - size)}>
                Previous views
              </button>
              <span>Page {Math.floor(offset / size) + 1}</span>
              <button disabled={!list.data.hasMore} onClick={() => setOffset(offset + size)}>
                Next views
              </button>
            </nav>
          )}
        </>
      )}
    </section>
  );
}
