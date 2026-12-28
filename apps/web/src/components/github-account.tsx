'use client';
import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { research } from '../lib/client';
import { displayTime } from '../lib/models';
import { ErrorMessage, Status } from './shared';

type GitHubConnection = { connected: boolean; login: string | null; connectedAt: string | null; storageAvailable: boolean };

const key = ['github-connection'];
const tokenPage = 'https://github.com/settings/tokens/new?scopes=public_repo&description=Ever%20Pinler';

function save(token: string | null) {
  if (token) return research<GitHubConnection>('github-connection', 'PUT', { token });
  return research<GitHubConnection>('github-connection', 'DELETE');
}

export function useGitHubConnection() {
  return useQuery({
    queryKey: key,
    queryFn: ({ signal }) => research<GitHubConnection>('github-connection', 'GET', undefined, undefined, signal)
  });
}

export function GitHubAccountRow() {
  const [open, setOpen] = useState(false);
  const connection = useGitHubConnection();
  const connected = connection.data?.connected ?? false;
  return (
    <article id="provider-github" className="plan-item provider-row">
      <div className="provider-heading">
        <div>
          <h3>GitHub</h3>
          <p>Opens the pull requests and issues you approve under Submissions</p>
        </div>
        {connection.data && <Status status={connected ? 'ready' : 'setup required'} />}
      </div>
      <ErrorMessage error={connection.error} />
      <details onToggle={(event) => setOpen(event.currentTarget.open)}>
        <summary>Manage GitHub</summary>
        {open && connection.data && <GitHubAccountEditor connection={connection.data} />}
      </details>
    </article>
  );
}

function GitHubAccountEditor({ connection }: { connection: GitHubConnection }) {
  const client = useQueryClient();
  const [confirmDisconnect, setConfirmDisconnect] = useState(false);
  const change = useMutation({
    mutationFn: save,
    onSuccess: (data) => {
      client.setQueryData(key, data);
      setConfirmDisconnect(false);
    }
  });
  if (connection.connected) {
    return (
      <div className="settings-editor">
        <p>
          Connected as <strong>{connection.login}</strong>
          {connection.connectedAt && <> since {displayTime(connection.connectedAt)}</>}. Pinler acts with this account only
          for entries you approve.
        </p>
        {confirmDisconnect ? (
          <div className="disconnect-confirm">
            <p>Forget this GitHub account? Entries already sent stay open on GitHub.</p>
            <div className="actions">
              <button disabled={change.isPending} onClick={() => change.mutate(null)}>
                Confirm disconnect
              </button>
              <button disabled={change.isPending} onClick={() => setConfirmDisconnect(false)}>
                Cancel
              </button>
            </div>
          </div>
        ) : (
          <button onClick={() => setConfirmDisconnect(true)}>Disconnect GitHub</button>
        )}
        <ErrorMessage error={change.error} />
      </div>
    );
  }
  return (
    <form
      method="post"
      className="settings-editor"
      autoComplete="off"
      onSubmit={(event) => {
        event.preventDefault();
        const input = event.currentTarget.elements.namedItem('token');
        if (!(input instanceof HTMLInputElement)) return;
        const token = input.value.trim();
        input.value = '';
        if (token) change.mutate(token);
      }}
    >
      <p>
        Pinler forks the list to this account, adds your approved entry to the fork and opens the pull request or issue in
        your name. It never merges and never touches other repositories.
      </p>
      <p className="muted">
        <a className="text-link" href={tokenPage} target="_blank" rel="noopener noreferrer">
          Create a classic token
        </a>{' '}
        with the public_repo scope and paste it here. Fine-grained tokens cannot open pull requests on lists you do not
        belong to.
      </p>
      {!connection.storageAvailable && (
        <p className="notice">
          An administrator must configure encrypted credential storage before you can connect GitHub.
        </p>
      )}
      <label>
        Classic token
        <input
          name="token"
          type="password"
          autoComplete="new-password"
          spellCheck={false}
          disabled={change.isPending || !connection.storageAvailable}
        />
      </label>
      <button className="primary" disabled={change.isPending || !connection.storageAvailable}>
        Connect GitHub
      </button>
      <ErrorMessage error={change.error} />
    </form>
  );
}
