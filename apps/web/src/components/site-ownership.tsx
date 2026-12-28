'use client';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { Project } from '../lib/models';
import { ownershipPath, ownershipSummary, type ProjectOwnership } from '../lib/ownership';
import { CopyButton, ErrorMessage } from './shared';
import styles from './site-ownership.module.css';

function Proofs({ ownership }: { ownership: ProjectOwnership }) {
  return (
    <dl className="metadata">
      <div>
        <dt>DNS record</dt>
        <dd>
          Add a TXT record on <code>{ownership.record.host}</code> with the value <code>{ownership.record.value}</code>{' '}
          <CopyButton label="Copy the value" text={ownership.record.value} />
        </dd>
      </div>
      <div>
        <dt>Or a meta tag</dt>
        <dd>
          Put <code>{ownership.metaTag}</code> in the head of https://{ownership.domain}/{' '}
          <CopyButton label="Copy the tag" text={ownership.metaTag} />
        </dd>
      </div>
    </dl>
  );
}

// Shows whether whoever runs this project also runs its site, and how to prove it.
export function SiteOwnership({ project }: { project: Project }) {
  const client = useQueryClient();
  const queryKey = ['ownership', project.id];
  const ownership = useQuery({
    queryKey,
    queryFn: ({ signal }) => research<ProjectOwnership>(ownershipPath(project.id), 'GET', undefined, undefined, signal)
  });
  const check = useMutation({
    mutationFn: () => research<ProjectOwnership>(ownershipPath(project.id) + '/check', 'POST'),
    onSuccess: checked => client.setQueryData(queryKey, checked)
  });
  const current = ownership.data;
  let state = 'queued';
  if (current?.verified) state = 'completed';
  let stateLabel = 'Not proven';
  if (current?.verified) stateLabel = 'Proven';
  let checkStyle = 'primary';
  if (current?.verified) checkStyle = 'text-button';
  let checkLabel = 'Check now';
  if (check.isPending) checkLabel = 'Checking…';
  return (
    <section className="panel">
      <div className="panel-title">
        <h2>Site ownership</h2>
        {current && <span className={'status status-' + state}><span aria-hidden="true" />{stateLabel}</span>}
      </div>
      <ErrorMessage error={ownership.error || check.error} />
      {ownership.isPending && <p role="status">Loading site ownership…</p>}
      {current && (
        <div className={styles.body}>
          <p className="muted">{ownershipSummary(current)}</p>
          {!current.verified && <Proofs ownership={current} />}
          {current.problems.length > 0 && (
            <ul className="muted">
              {current.problems.map(problem => <li key={problem}>{problem}</li>)}
            </ul>
          )}
          <div className={styles.controls}>
            <button className={checkStyle} disabled={check.isPending}
              onClick={() => check.mutate()}>
              {checkLabel}
            </button>
            {current.verified && <span className="muted">Keep the record or the tag: each check reads it again.</span>}
          </div>
        </div>
      )}
    </section>
  );
}
