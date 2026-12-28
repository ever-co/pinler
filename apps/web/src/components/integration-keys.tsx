'use client';

import { useEffect, useRef, useState, type FormEvent } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Copy } from 'lucide-react';
import { accountRequest, AccountError } from './login-account';
import shared from './sign-in-settings.module.css';
import styles from './integration-keys.module.css';

type Scope = 'read' | 'research';
type KeyRecord = {
  id: string;
  name: string;
  scope: Scope;
  createdAt: string;
  expiresAt: string;
  revokedAt: string | null;
};
type OneTimeKey = { id: string; name: string; value: string };
const listKey = ['account', 'integration-keys'];
const scopes = { read: 'Read only', research: 'Research' };
const time = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' });
function KeyTime({ value }: { value: string }) {
  return <time dateTime={value}>{time.format(new Date(value))} UTC</time>;
}

function KeyReveal({ issued, dismiss }: { issued: OneTimeKey; dismiss: () => void }) {
  const [visible, setVisible] = useState(false);
  const [feedback, setFeedback] = useState('');
  const field = useRef<HTMLInputElement>(null);
  async function copy() {
    try {
      await navigator.clipboard.writeText(issued.value);
      setFeedback('Key copied.');
    } catch {
      setVisible(true);
      requestAnimationFrame(() => {
        field.current?.focus();
        field.current?.select();
      });
      setFeedback('Copy the selected key using your browser.');
    }
  }
  return (
    <section className={'panel ' + styles.section} aria-labelledby="issued-key">
      <h2 id="issued-key">Save your new key</h2>
      <p id="key-once">
        This is the only time you can copy the key for <strong>{issued.name}</strong>.
      </p>
      <label>
        New integration key
        <input
          ref={field}
          className={styles.secret}
          type={visible ? 'text' : 'password'}
          autoFocus
          aria-describedby="key-once"
          readOnly
          value={issued.value}
          autoComplete="off"
          spellCheck={false}
        />
      </label>
      <div className={styles.controls}>
        <button type="button" className="primary" onClick={copy}>
          <Copy aria-hidden="true" /> Copy key
        </button>
        <button type="button" aria-pressed={visible} onClick={() => setVisible(!visible)}>
          {visible ? 'Hide key' : 'Show key'}
        </button>
        <button type="button" onClick={dismiss}>
          Done
        </button>
      </div>
      {feedback && <p role="status">{feedback}</p>}
    </section>
  );
}

export function IntegrationKeys({ onSignOut }: { onSignOut: () => Promise<void> }) {
  const client = useQueryClient();
  const [issued, setIssued] = useState<OneTimeKey | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);
  const [scope, setScope] = useState<Scope>('read');
  const [notice, setNotice] = useState('');
  useEffect(() => {
    const discard = () => setIssued(null);
    window.addEventListener('pagehide', discard);
    return () => window.removeEventListener('pagehide', discard);
  }, []);
  const list = useQuery<KeyRecord[]>({
    queryKey: listKey,
    queryFn: ({ signal }) => accountRequest('integration-keys', undefined, signal),
    staleTime: 0
  });
  const create = useMutation({
    mutationFn: async (input: { name: string; scope: Scope; expiresInDays: number }) => {
      const result = await accountRequest('create-integration-key', input);
      if (typeof result?.key !== 'string' || typeof result?.record?.id !== 'string')
        throw new Error('Invalid key response');
      // The mutation cache only receives completion. The one-time credential stays in this panel.
      setIssued({ value: result.key, id: result.record.id, name: result.record.name });
      setScope('read');
      await client.invalidateQueries({ queryKey: listKey });
    },
    onMutate: () => {
      setNotice('');
      setConfirm(null);
    }
  });
  const revoke = useMutation({
    mutationFn: async (entry: KeyRecord) => {
      await accountRequest('revoke-integration-key', { id: entry.id });
      setIssued((current) => (current?.id === entry.id ? null : current));
      setConfirm(null);
      setNotice(entry.name + ' revoked.');
      await client.invalidateQueries({ queryKey: listKey });
    },
    onMutate: () => setNotice('')
  });
  const error = create.error ?? revoke.error ?? list.error;
  const expired = error instanceof AccountError && error.status === 401;
  const freshRequired = error instanceof AccountError && error.code === 'SESSION_NOT_FRESH';
  const blocked = expired || freshRequired || create.isPending || revoke.isPending;
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (blocked) return;
    revoke.reset();
    const data = new FormData(event.currentTarget);
    const name = String(data.get('name') ?? '').trim();
    if (!name) {
      const input = event.currentTarget.elements.namedItem('name') as HTMLInputElement;
      input.setCustomValidity('Enter a key name.');
      input.reportValidity();
      return;
    }
    create.mutate({ name, scope, expiresInDays: Number(data.get('days')) });
  }
  return (
    <div className={shared.settings}>
      {!!error && (
        <div role="alert" className="notice error">
          {expired ? (
            <>
              Your session expired. <a href="/account/integration-keys">Sign in again</a> to manage your
              keys.
            </>
          ) : freshRequired ? (
            <>
              Sign in again before changing keys.{' '}
              <button type="button" className={shared.textButton} onClick={onSignOut}>
                Sign out to continue
              </button>
            </>
          ) : (
            'Could not load or update your integration keys. Try again.'
          )}
        </div>
      )}
      {notice && (
        <p role="status" className="notice">
          {notice}
        </p>
      )}
      {issued ? (
        <KeyReveal issued={issued} dismiss={() => setIssued(null)} />
      ) : (
        <section className={'panel ' + styles.section} aria-labelledby="create-key">
          <h2 id="create-key">Create an integration key</h2>
          <p>Connect Ever Works, an MCP client or a REST integration to your research workspace.</p>
          <form onSubmit={submit}>
            <label>
              Key name
              <input
                name="name"
                required
                maxLength={80}
                autoComplete="off"
                placeholder="Ever Works reporting"
                onInput={(e) => e.currentTarget.setCustomValidity('')}
              />
            </label>
            <div className={styles.fields}>
              <label>
                Access
                <select
                  value={scope}
                  onChange={(e) => setScope(e.target.value as Scope)}
                  aria-describedby="key-access"
                >
                  <option value="read">Read only</option>
                  <option value="research">Research</option>
                </select>
              </label>
              <label>
                Expires in days
                <input type="number" name="days" defaultValue={90} min={1} max={365} step={1} required />
              </label>
            </div>
            <p id="key-access">
              {scope === 'read'
                ? 'Read projects and stored research evidence.'
                : 'Read projects and evidence, submit manual runs, and prepare briefs. Metered runs use the workspace’s allowance.'}
            </p>
            <button type="submit" className="primary" disabled={blocked}>
              {create.isPending ? 'Creating…' : 'Create key'}
            </button>
          </form>
        </section>
      )}
      <section className={'panel ' + styles.section} aria-labelledby="existing-keys">
        <h2 id="existing-keys">Issued keys</h2>
        {list.isPending ? (
          <p role="status">Loading keys…</p>
        ) : list.isError ? (
          <button type="button" onClick={() => list.refetch()}>
            Try again
          </button>
        ) : !list.data?.length ? (
          <p>You haven’t issued any integration keys.</p>
        ) : (
          <ul className={styles.entries}>
            {list.data.map((entry) => {
              const expiredAt = Date.parse(entry.expiresAt) <= Date.now();
              return (
                <li key={entry.id}>
                  <div className={styles.row}>
                    <div>
                      <h3>{entry.name}</h3>
                      <span className="muted">{scopes[entry.scope]}</span>
                    </div>
                    {!entry.revokedAt && !expiredAt && confirm !== entry.id && (
                      <button
                        type="button"
                        aria-label={'Revoke ' + entry.name}
                        disabled={blocked}
                        onClick={() => {
                          setConfirm(entry.id);
                          setNotice('');
                        }}
                      >
                        Revoke
                      </button>
                    )}
                  </div>
                  <dl className={styles.dates}>
                    <div>
                      <dt>Created</dt>
                      <dd>
                        <KeyTime value={entry.createdAt} />
                      </dd>
                    </div>
                    <div>
                      <dt>{expiredAt ? 'Expired' : 'Expires'}</dt>
                      <dd>
                        <KeyTime value={entry.expiresAt} />
                      </dd>
                    </div>
                    {entry.revokedAt && (
                      <div>
                        <dt>Revoked</dt>
                        <dd>
                          <KeyTime value={entry.revokedAt} />
                        </dd>
                      </div>
                    )}
                  </dl>
                  {confirm === entry.id && (
                    <div className={styles.confirm}>
                      <p>Revoking this key stops requests from integrations that use it.</p>
                      <div className={styles.controls}>
                        <button
                          type="button"
                          disabled={blocked}
                          onClick={() => {
                            create.reset();
                            revoke.mutate(entry);
                          }}
                        >
                          Confirm revocation
                        </button>
                        <button type="button" onClick={() => setConfirm(null)}>
                          Cancel
                        </button>
                      </div>
                    </div>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </section>
    </div>
  );
}
