'use client';
import { useState } from 'react';
import Link from 'next/link';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import type { Project } from '../lib/models';
import { articleFileExample, syncLine, type ArticleExtension, type ContentRepository, type RepositoryCheck,
  type RepositorySync } from '../lib/publishing';
import { useGitHubConnection } from './github-account';
import { AttemptLog } from './content-publishing';
import { Empty, ErrorMessage } from './shared';
import submissionStyles from './submissions.module.css';
import styles from './content.module.css';

type RepositoryChanges = Partial<Pick<ContentRepository, 'repository' | 'branch' | 'folder' | 'extension' | 'enabled'>>;

function useContentRepository(projectId: string) {
  return useQuery({
    queryKey: ['content-repository', projectId],
    queryFn: ({ signal }) => research<ContentRepository>('projects/' + projectId + '/content/repository', 'GET', undefined,
      undefined, signal)
  });
}

function useSaveRepository(projectId: string) {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (body: RepositoryChanges) => research<ContentRepository>('projects/' + projectId + '/content/repository',
      'PATCH', body),
    onSuccess: saved => client.setQueryData(['content-repository', projectId], saved)
  });
}

function syncLink(sync: RepositorySync) {
  if (!sync.pullRequestUrl) return null;
  return { href: sync.pullRequestUrl, label: 'Open pull request #' + sync.pullRequestNumber };
}

// Sites built from Markdown files in a GitHub repository get each change as a pull request.
export function Repository({ project }: { project: Project }) {
  const github = useGitHubConnection();
  const settings = useContentRepository(project.id);
  const save = useSaveRepository(project.id);
  const [editing, setEditing] = useState(false);
  const data = settings.data;
  const connected = github.data?.connected ?? false;
  const notConnected = github.data !== undefined && !connected;
  const hasRepository = Boolean(data?.repository);
  const wantsForm = editing || !hasRepository;
  const showForm = data !== undefined && wantsForm;
  const showSummary = hasRepository && !showForm;
  let cancel: (() => void) | undefined;
  if (hasRepository) cancel = () => setEditing(false);
  return (
    <section className="panel" id="repository">
      <div className="panel-title">
        <h2>GitHub repository</h2>
        {data?.enabled && hasRepository && <span className="counter">On</span>}
      </div>
      <p className={submissionStyles.intro}>
        For sites built from Markdown files. Publishing an article opens a pull request that adds or updates its file in
        the repository, and taking it down opens one that removes it. You merge it, or your branch rules and checks do.
      </p>
      <ErrorMessage error={settings.error || github.error} />
      {settings.isPending && <p role="status">Loading…</p>}
      {notConnected && (
        <Empty title="Connect a GitHub account first">
          <p>
            Pinler opens the pull requests with the account connected under{' '}
            <Link className="text-link" href="/providers#provider-github">Workspace providers</Link>. A private repository
            needs a token with the repo scope.
          </p>
        </Empty>
      )}
      {showForm && (
        <RepositoryForm current={data!} pending={save.isPending} error={save.error} onCancel={cancel}
          onSave={changes => save.mutate(changes, { onSuccess: () => setEditing(false) })} />
      )}
      {showSummary && (
        <RepositorySummary project={project} repository={data!} onEdit={() => setEditing(true)}
          onToggle={() => save.mutate({ enabled: !data!.enabled })} toggling={save.isPending} />
      )}
      {hasRepository && (
        <AttemptLog<RepositorySync>
          queryKey={['content-repository-syncs', project.id]}
          listPath={'projects/' + project.id + '/content/repository-syncs?limit=20'}
          retryPath={syncId => 'projects/' + project.id + '/content/repository-syncs/' + syncId + '/retry'}
          line={syncLine}
          link={syncLink}
          loading="Loading pull requests…"
          empty="No pull request yet. Publishing an article opens the first one."
        />
      )}
    </section>
  );
}

interface FormProps {
  current: ContentRepository;
  pending: boolean;
  error: Error | null;
  onSave: (changes: RepositoryChanges) => void;
  onCancel?: () => void;
}

function RepositoryForm({ current, pending, error, onSave, onCancel }: FormProps) {
  return (
    <form className={styles.siteForm} onSubmit={event => {
      event.preventDefault();
      const form = new FormData(event.currentTarget);
      const branch = String(form.get('branch') ?? '').trim();
      onSave({
        repository: String(form.get('repository') ?? ''),
        branch: branch || null,
        folder: String(form.get('folder') ?? ''),
        extension: String(form.get('extension') ?? 'md') as ArticleExtension,
      });
    }}>
      <label>Repository <span className="optional">owner/name</span>
        <input name="repository" required maxLength={140} defaultValue={current.repository ?? ''} placeholder="acme/website" />
      </label>
      <label>Folder for articles <span className="optional">Leave empty for the repository root</span>
        <input name="folder" maxLength={300} defaultValue={current.folder} placeholder="content/blog" />
      </label>
      <label>File type
        <select name="extension" defaultValue={current.extension}>
          <option value="md">Markdown (.md)</option>
          <option value="mdx">MDX (.mdx)</option>
        </select>
      </label>
      <label>Branch the site builds from <span className="optional">Leave empty for the default branch</span>
        <input name="branch" maxLength={200} defaultValue={current.branch ?? ''} placeholder="main" />
      </label>
      <ErrorMessage error={error} />
      <div className="actions">
        <button className="primary" disabled={pending}>{pending ? 'Saving…' : 'Save repository'}</button>
        {onCancel && <button type="button" className="text-button" onClick={onCancel}>Cancel</button>}
      </div>
    </form>
  );
}

interface SummaryProps {
  project: Project;
  repository: ContentRepository;
  onEdit: () => void;
  onToggle: () => void;
  toggling: boolean;
}

function RepositorySummary({ project, repository, onEdit, onToggle, toggling }: SummaryProps) {
  const check = useMutation({
    mutationFn: () => research<RepositoryCheck>('projects/' + project.id + '/content/repository/check', 'POST'),
  });
  const result = check.data;
  const blocked = result !== undefined && !result.canPush;
  let branch = 'The default branch';
  if (repository.branch) branch = repository.branch;
  let toggleLabel = 'Turn on';
  if (repository.enabled) toggleLabel = 'Turn off';
  return (
    <div className={styles.keyFile}>
      <dl className="metadata">
        <div>
          <dt>Repository</dt>
          <dd><code className={styles.address}>{repository.repository}</code></dd>
        </div>
        <div>
          <dt>Branch</dt>
          <dd>{branch}</dd>
        </div>
        <div>
          <dt>Articles go to</dt>
          <dd><code className={styles.address}>{articleFileExample(repository)}</code></dd>
        </div>
      </dl>
      {!repository.enabled && <p className="muted">Turned off. Publishing opens no pull request until you turn it on.</p>}
      <div className="actions">
        <button className="text-button" disabled={check.isPending} onClick={() => check.mutate()}>
          {check.isPending ? 'Checking…' : 'Check access'}
        </button>
        <button className="text-button" onClick={onEdit}>Change</button>
        <button className="text-button" disabled={toggling} onClick={onToggle}>{toggleLabel}</button>
      </div>
      {result && <p role="status" className={blocked ? styles.blocking : 'muted'}>{result.message}</p>}
      <ErrorMessage error={check.error} />
    </div>
  );
}
