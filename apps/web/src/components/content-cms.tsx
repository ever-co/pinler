'use client';
import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { Project } from '../lib/models';
import { cmsKindLabels, cmsSyncLine, connectionLine, type CmsCheck, type CmsConnection, type CmsKind, type CmsPublishMode,
  type CmsSync } from '../lib/publishing';
import { AttemptLog } from './content-publishing';
import { Empty, ErrorMessage } from './shared';
import submissionStyles from './submissions.module.css';
import styles from './content.module.css';

interface Credentials {
  user?: string;
  password?: string;
  key?: string;
}
type ConnectionInput = Credentials & { kind: CmsKind; siteUrl: string; publishAs: CmsPublishMode };
type ConnectionChanges = Credentials & Partial<Pick<CmsConnection, 'enabled' | 'publishAs'>>;

function connectionsPath(projectId: string) {
  return 'projects/' + projectId + '/content/cms-connections';
}

function useConnectionsRefresh(projectId: string) {
  const client = useQueryClient();
  return () => client.invalidateQueries({ queryKey: ['content-cms-connections', projectId] });
}

function postLink(sync: CmsSync) {
  if (!sync.remoteUrl) return null;
  return { href: sync.remoteUrl, label: 'Open the post' };
}

// The sign-in fields of one kind of site, read from a form.
function credentialsFrom(form: FormData, kind: CmsKind): Credentials {
  const value = (name: string) => String(form.get(name) ?? '').trim();
  if (kind === 'ghost') return { key: value('key') };
  const credentials: Credentials = { password: value('password') };
  const user = value('user');
  if (user) credentials.user = user;
  return credentials;
}

// Sites on WordPress or Ghost get each published article as a post, through their own API.
export function CmsConnections({ project }: { project: Project }) {
  const path = connectionsPath(project.id);
  const refresh = useConnectionsRefresh(project.id);
  const connections = useQuery({
    queryKey: ['content-cms-connections', project.id],
    queryFn: ({ signal }) => research<CmsConnection[]>(path, 'GET', undefined, undefined, signal)
  });
  const add = useMutation({
    mutationFn: (input: ConnectionInput) => research<CmsConnection>(path, 'POST', input),
    onSuccess: refresh
  });
  const none = connections.data?.length === 0;
  return (
    <section className="panel" id="cms">
      <div className="panel-title">
        <h2>WordPress and Ghost</h2>
        {connections.data && <span className="counter">{connections.data.length}</span>}
      </div>
      <p className={submissionStyles.intro}>
        Publishing an article creates or updates its post on the site, and taking it down turns the post back into a
        draft. Pinler only edits the posts it created, and never deletes one.
      </p>
      <ErrorMessage error={connections.error} />
      {connections.isPending && <p role="status">Loading sites…</p>}
      {none && (
        <Empty title="No site connected yet">
          <p>Connect a WordPress or Ghost site to send it every article you publish here.</p>
        </Empty>
      )}
      {connections.data?.map(connection => <ConnectionRow key={connection.id} project={project} connection={connection} />)}
      <details className={styles.add}>
        <summary>Connect a site</summary>
        <ConnectionForm pending={add.isPending} error={add.error}
          onSave={(input, form) => add.mutate(input, { onSuccess: () => form.reset() })} />
      </details>
    </section>
  );
}

function ConnectionForm({ pending, error, onSave }: {
  pending: boolean; error: Error | null; onSave: (input: ConnectionInput, form: HTMLFormElement) => void;
}) {
  const [kind, setKind] = useState<CmsKind>('wordpress');
  let connectLabel = 'Connect site';
  if (pending) connectLabel = 'Connecting…';
  return (
    <form method="post" onSubmit={event => {
      event.preventDefault();
      const form = event.currentTarget;
      const data = new FormData(form);
      const siteUrl = String(data.get('siteUrl') ?? '').trim();
      const publishAs = String(data.get('publishAs') ?? 'publish') as CmsPublishMode;
      onSave({ kind, siteUrl, publishAs, ...credentialsFrom(data, kind) }, form);
    }}>
      <label>Site
        <select name="kind" value={kind} onChange={event => setKind(event.target.value as CmsKind)}>
          <option value="wordpress">WordPress</option>
          <option value="ghost">Ghost</option>
        </select>
      </label>
      <label>Site address <span className="optional">With its folder if the site lives in one</span>
        <input name="siteUrl" type="url" required maxLength={2048} placeholder="https://example.com/blog" />
      </label>
      <CredentialFields kind={kind} />
      <label>New posts
        <select name="publishAs" defaultValue="publish">
          <option value="publish">Go live when published here</option>
          <option value="draft">Wait as drafts on the site</option>
        </select>
      </label>
      <ErrorMessage error={error} />
      <div className="actions">
        <button className="primary" disabled={pending}>{connectLabel}</button>
      </div>
    </form>
  );
}

function CredentialFields({ kind, keepsUser = false }: { kind: CmsKind; keepsUser?: boolean }) {
  if (kind === 'ghost') {
    return (
      <label>Admin API key <span className="optional">Settings, Integrations, Add custom integration</span>
        <input name="key" required maxLength={200} autoComplete="off" spellCheck={false} />
      </label>
    );
  }
  let userHint = 'The WordPress account Pinler posts as';
  if (keepsUser) userHint = 'Leave empty to keep the saved one';
  return (
    <>
      <label>User name <span className="optional">{userHint}</span>
        <input name="user" required={!keepsUser} maxLength={200} autoComplete="off" />
      </label>
      <label>Application password <span className="optional">Users, Profile, Application passwords</span>
        <input name="password" type="password" required maxLength={200} autoComplete="new-password" />
      </label>
    </>
  );
}

function ConnectionRow({ project, connection }: { project: Project; connection: CmsConnection }) {
  const path = connectionsPath(project.id) + '/' + connection.id;
  const refresh = useConnectionsRefresh(project.id);
  const [open, setOpen] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [replacing, setReplacing] = useState(false);
  const change = useMutation({
    mutationFn: (changes: ConnectionChanges) => research<CmsConnection>(path, 'PATCH', changes),
    onSuccess: refresh
  });
  const remove = useMutation({
    mutationFn: () => research<CmsConnection>(path, 'DELETE'),
    onSuccess: refresh
  });
  const check = useMutation({
    mutationFn: () => research<CmsCheck>(path + '/check', 'POST'),
  });
  const result = check.data;
  const refused = result !== undefined && !result.ok;
  let postsLabel = 'Posts';
  if (open) postsLabel = 'Hide posts';
  let checkLabel = 'Check access';
  if (check.isPending) checkLabel = 'Checking…';
  let toggleLabel = 'Turn on';
  if (connection.enabled) toggleLabel = 'Turn off';
  let removeLabel = 'Remove it';
  if (remove.isPending) removeLabel = 'Removing…';
  let saveLabel = 'Save ' + cmsKindLabels[connection.kind] + ' sign-in';
  if (change.isPending) saveLabel = 'Saving…';
  let resultClass = 'muted';
  if (refused) resultClass = styles.blocking;
  let modeLabel = 'Leave posts as drafts';
  let otherMode: CmsPublishMode = 'draft';
  if (connection.publishAs === 'draft') {
    modeLabel = 'Publish posts live';
    otherMode = 'publish';
  }
  return (
    <article className="plan-item">
      <div className={submissionStyles.row}>
        <div>
          <h3 className={styles.address}>{connection.siteUrl}</h3>
          <p className="muted">{connectionLine(connection)}</p>
        </div>
        <div className="actions">
          <button className="text-button" aria-expanded={open} onClick={() => setOpen(!open)}>
            {postsLabel}
          </button>
          <button className="text-button" disabled={check.isPending} onClick={() => check.mutate()}>
            {checkLabel}
          </button>
          <button className="text-button" disabled={change.isPending} onClick={() => change.mutate({ publishAs: otherMode })}>
            {modeLabel}
          </button>
          <button className="text-button" aria-expanded={replacing} onClick={() => setReplacing(!replacing)}>
            Replace sign-in
          </button>
          <button className="text-button" disabled={change.isPending} onClick={() => change.mutate({ enabled: !connection.enabled })}>
            {toggleLabel}
          </button>
          {!removing && <button className="text-button" onClick={() => setRemoving(true)}>Remove</button>}
        </div>
      </div>
      {result && <p role="status" className={resultClass}>{result.message}</p>}
      {removing && (
        <div className="actions">
          <span className="muted">Pinler stops sending to this site. The posts it made stay there.</span>
          <button className="text-button" disabled={remove.isPending} onClick={() => remove.mutate()}>
            {removeLabel}
          </button>
          <button className="text-button" onClick={() => setRemoving(false)}>Keep it</button>
        </div>
      )}
      {replacing && (
        <div className={styles.detail}>
          <form className={styles.siteForm} onSubmit={event => {
            event.preventDefault();
            const credentials = credentialsFrom(new FormData(event.currentTarget), connection.kind);
            change.mutate(credentials, { onSuccess: () => setReplacing(false) });
          }}>
            <CredentialFields kind={connection.kind} keepsUser />
            <div className="actions">
              <button className="primary" disabled={change.isPending}>{saveLabel}</button>
              <button type="button" className="text-button" onClick={() => setReplacing(false)}>Cancel</button>
            </div>
          </form>
        </div>
      )}
      <ErrorMessage error={change.error || remove.error || check.error} />
      {open && (
        <AttemptLog<CmsSync>
          queryKey={['content-cms-syncs', project.id, connection.id]}
          listPath={path + '/syncs?limit=20'}
          retryPath={syncId => 'projects/' + project.id + '/content/cms-syncs/' + syncId + '/retry'}
          line={cmsSyncLine}
          link={postLink}
          loading="Loading posts…"
          empty="No post yet. Publishing an article sends the first one."
        />
      )}
    </article>
  );
}
