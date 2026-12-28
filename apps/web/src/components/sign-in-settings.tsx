'use client';

import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { accountRequest, AccountError, providerDestination, type LoginMethods } from './login-account';
import styles from './sign-in-settings.module.css';

const names = {
  credential: 'Email and password',
  'ever-id': 'Ever ID',
  google: 'Google',
  github: 'GitHub',
  facebook: 'Facebook',
  linkedin: 'LinkedIn'
};
type Provider = keyof typeof names;
type LinkedAccount = { id: string; providerId: Provider; canDisconnect: boolean };
type Change =
  | { action: 'connect'; provider: Provider }
  | { action: 'disconnect'; account: LinkedAccount };
export type SignInSettingsProps = { methods: LoginMethods; linkFailed: boolean };

async function listAccounts(signal: AbortSignal): Promise<LinkedAccount[]> {
  const result: unknown = await accountRequest('list-accounts', undefined, signal);
  if (
    !Array.isArray(result) ||
    result.some(
      (row) =>
        !row ||
        typeof row.id !== 'string' ||
        typeof row.providerId !== 'string' ||
        typeof row.canDisconnect !== 'boolean'
    )
  ) {
    throw new Error('Could not read your sign-in methods.');
  }
  return result.filter((row) => Object.hasOwn(names, row.providerId));
}

export function SignInSettings({
  methods,
  linkFailed,
  onSignOut
}: SignInSettingsProps & { onSignOut: () => Promise<void> }) {
  const client = useQueryClient();
  const [notice, setNotice] = useState('');
  const [callbackError, setCallbackError] = useState(linkFailed);
  const accounts = useQuery({
    queryKey: ['account', 'sign-in-methods'],
    queryFn: ({ signal }) => listAccounts(signal),
    staleTime: 0
  });
  const change = useMutation({
    mutationFn: async (input: Change) => {
      if (input.action === 'disconnect') {
        await accountRequest('unlink-account', { accountId: input.account.id });
        await client.invalidateQueries({ queryKey: ['account', 'sign-in-methods'] });
        setNotice(names[input.account.providerId] + ' disconnected.');
        return;
      }
      const result = await accountRequest('link-social', {
        provider: input.provider,
        callbackURL: '/account/sign-in',
        errorCallbackURL: '/account/sign-in?error=link',
        disableRedirect: true
      });
      window.location.assign(providerDestination(result?.url));
    },
    onMutate: () => {
      setNotice('');
      setCallbackError(false);
    }
  });
  const error = change.error ?? accounts.error;
  const expired = error instanceof AccountError && error.status === 401;
  const freshRequired = error instanceof AccountError && error.code === 'SESSION_NOT_FRESH';
  const lastMethod = error instanceof AccountError && error.code === 'LAST_SIGN_IN_METHOD';
  const available: Provider[] = [...(methods.everId ? ['ever-id' as const] : []), ...methods.social];
  const connectable = available.filter((id) => !accounts.data?.some((row) => row.providerId === id));
  const blocked = change.isPending || expired || freshRequired;
  return (
    <div className={styles.settings}>
      {callbackError && (
        <p className="notice error" role="alert">
          The provider did not connect. Sign in to the provider with the verified email used for this
          workspace and try again.
        </p>
      )}
      {!!error && (
        <div className="notice error" role="alert">
          {expired ? (
            <>
              Your session expired. <a href="/account/sign-in">Sign in again</a> to manage your methods.
            </>
          ) : freshRequired ? (
            <>
              Sign in again before changing these methods.{' '}
              <button type="button" className={styles.textButton} onClick={onSignOut}>
                Sign out to continue
              </button>
            </>
          ) : lastMethod ? (
            'Keep at least one available sign-in method. Connect another provider first.'
          ) : (
            'Could not load or update your sign-in methods. Try again.'
          )}
        </div>
      )}
      {notice && (
        <p className="notice" role="status">
          {notice}
        </p>
      )}
      {accounts.isPending ? (
        <p className="muted" role="status">
          Loading sign-in methods…
        </p>
      ) : (
        accounts.data && (
          <>
            <section className={'panel ' + styles.group} aria-labelledby="connected-methods">
              <h2 id="connected-methods">Connected methods</h2>
              {!accounts.data.length && !methods.magicLink && (
                <p className="muted">No connected methods reported.</p>
              )}
              <ul className={styles.methods}>
                {accounts.data.map((row) => {
                  const isAvailable =
                    row.providerId === 'credential'
                      ? methods.emailPassword
                      : available.includes(row.providerId);
                  return (
                    <li key={row.id}>
                      <div>
                        <strong>{names[row.providerId]}</strong>
                        <small>
                          {!isAvailable
                            ? 'Disabled in this workspace'
                            : row.providerId !== 'credential' && !row.canDisconnect
                              ? 'Keep this method until you connect another.'
                              : 'Connected'}
                        </small>
                      </div>
                      {row.providerId !== 'credential' && row.canDisconnect && (
                        <button
                          type="button"
                          disabled={blocked}
                          onClick={() => change.mutate({ action: 'disconnect', account: row })}
                        >
                          Disconnect {names[row.providerId]}
                        </button>
                      )}
                    </li>
                  );
                })}
                {methods.magicLink && (
                  <li>
                    <div>
                      <strong>Email sign-in link</strong>
                      <small>Available for your verified email address</small>
                    </div>
                  </li>
                )}
              </ul>
            </section>
            {connectable.length > 0 && (
              <section className={'panel ' + styles.group} aria-labelledby="available-methods">
                <h2 id="available-methods">Connect a provider</h2>
                <p>Use the verified email address for this account to keep your projects together.</p>
                <ul className={styles.methods}>
                  {connectable.map((id) => (
                    <li key={id}>
                      <strong>{names[id]}</strong>
                      <button
                        type="button"
                        disabled={blocked}
                        aria-label={'Connect ' + names[id]}
                        onClick={() => change.mutate({ action: 'connect', provider: id })}
                      >
                        Connect
                      </button>
                    </li>
                  ))}
                </ul>
              </section>
            )}
          </>
        )
      )}
      {accounts.isError && !expired && (
        <button type="button" onClick={() => accounts.refetch()}>
          Try again
        </button>
      )}
    </div>
  );
}
