// SPDX-License-Identifier: Apache-2.0
// Sign-in methods: the ways the person signs in, and the providers they can connect, in the words of the old page.
import { useFrame } from '@ever-pinler/contract-feature/view';
import { SettingsList, SettingsRow } from '@ever-pinler/kit-ui';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { accountCall, type SignIn, SignInError } from '@ever-pinler/runtime-web-client';
import type { JSX } from '@solidjs/web';
import { createSignal, For, Match, Show, Switch } from 'solid-js';
import { providerDestination } from './account.ts';
import styles from './account.module.css';
import { providerName } from './providers.tsx';
import { text } from './texts/texts.ts';

interface Method {
  id: string;
  providerId: string;
  canDisconnect: boolean;
}

type Change = { action: 'connect'; provider: string } | { action: 'disconnect'; method: Method };

const key = ['identity', 'sign-in-methods'];
const known = new Set(['credential', 'ever-id', 'google', 'github', 'facebook', 'linkedin']);

function isMethod(row: unknown): row is Method {
  if (!row || typeof row !== 'object') return false;
  const { id, providerId, canDisconnect } = row as Record<string, unknown>;
  return typeof id === 'string' && typeof providerId === 'string' && typeof canDisconnect === 'boolean';
}

async function readMethods(): Promise<Method[]> {
  const rows: unknown = await accountCall('list-accounts');
  if (!Array.isArray(rows) || !rows.every(isMethod)) throw new Error(text('methodsUnreadable'));
  return rows.filter((row) => known.has(row.providerId));
}

/** The name of a method as the page shows it. */
function nameOf(providerId: string): string {
  if (providerId === 'credential') return text('emailAndPassword');
  if (providerId === 'ever-id') return text('everId');
  return providerName(providerId);
}

function codeOf(error: unknown): string | undefined {
  if (!(error instanceof SignInError)) return undefined;
  if (error.status === 401) return 'expired';
  return error.code;
}

/** What went wrong, in the words of the old page. */
function Problem(props: { error: unknown; onSignOut: () => void }) {
  return (
    <div role="alert" class="notice error">
      <Switch fallback={text('methodsFailed')}>
        <Match when={codeOf(props.error) === 'expired'}>
          {text('sessionExpired')} <a href="/account/sign-in">{text('signInAgain')}</a> {text('toManageMethods')}
        </Match>
        <Match when={codeOf(props.error) === 'SESSION_NOT_FRESH'}>
          {text('signInBeforeMethods')}{' '}
          <button type="button" class="text-button" onClick={() => props.onSignOut()}>
            {text('signOutToContinue')}
          </button>
        </Match>
        <Match when={codeOf(props.error) === 'LAST_SIGN_IN_METHOD'}>{text('keepOneMethod')}</Match>
      </Switch>
    </div>
  );
}

function statusOf(method: Method, methods: SignIn['methods'], offered: readonly string[]): string {
  const isOffered = method.providerId === 'credential' ? methods.emailPassword : offered.includes(method.providerId);
  if (!isOffered) return text('disabledHere');
  if (method.providerId !== 'credential' && !method.canDisconnect) return text('keepThisMethod');
  return text('connected');
}

/** Sign-in methods. */
export default function SignInMethods() {
  const frame = useFrame();
  const cache = useCache();
  const methods = () => frame.boot().signIn.methods;
  const offered = () => [...(methods().everId ? ['ever-id'] : []), ...methods().social];
  const [notice, setNotice] = createSignal('');
  // Any mark the provider sent back means it did not connect, as on the old page.
  const [linkFailed, setLinkFailed] = createSignal(new URLSearchParams(window.location.search).has('error'));
  const list = query(() => ({ key, read: readMethods, freshFor: 0 }));
  const change = mutation<Change>({
    onStart: () => {
      setNotice('');
      setLinkFailed(false);
    },
    run: async (input) => {
      if (input.action === 'disconnect') {
        await accountCall('unlink-account', { accountId: input.method.id });
        await cache.invalidate(key);
        setNotice(text('disconnected', { name: nameOf(input.method.providerId) }));
        return;
      }
      const answer = await accountCall<{ url?: unknown }>('link-social', {
        provider: input.provider,
        callbackURL: '/account/sign-in',
        errorCallbackURL: '/account/sign-in?error=link',
        disableRedirect: true,
      });
      window.location.assign(providerDestination(answer?.url));
    },
  });
  const error = () => change.error() ?? list.error();
  const isBlocked = () => {
    const code = codeOf(error());
    return change.working() || code === 'expired' || code === 'SESSION_NOT_FRESH';
  };
  const connectable = () => offered().filter((id) => !list.data()?.some((row) => row.providerId === id));
  const action = (label: string, input: Change, name?: string): JSX.Element => (
    <button type="button" disabled={isBlocked()} aria-label={name} onClick={() => change.start(input)}>
      {label}
    </button>
  );
  return (
    <div class={styles.page}>
      <Show when={linkFailed()}>
        <p role="alert" class="notice error">
          {text('linkFailed')}
        </p>
      </Show>
      <Show when={error()}>{(found) => <Problem error={found()} onSignOut={() => frame.signOut()} />}</Show>
      <Show when={notice()}>
        <p role="status" class="notice">
          {notice()}
        </p>
      </Show>
      <Show
        when={list.data()}
        fallback={
          <Show
            when={list.failed()}
            fallback={
              <p role="status" class="muted">
                {text('methodsLoading')}
              </p>
            }
          >
            <Show when={codeOf(list.error()) !== 'expired'}>
              <div>
                <button type="button" onClick={() => list.readAgain()}>
                  {text('tryAgain')}
                </button>
              </div>
            </Show>
          </Show>
        }
      >
        {(rows) => (
          <>
            <section class={styles.group} aria-labelledby="connected-methods">
              <h2 id="connected-methods">{text('connectedMethods')}</h2>
              <Show when={rows().length === 0 && !methods().magicLink}>
                <p class="muted">{text('noMethods')}</p>
              </Show>
              <SettingsList label={text('connectedMethods')}>
                <For each={rows()}>
                  {(row) => (
                    <SettingsRow
                      name={nameOf(row.providerId)}
                      line={statusOf(row, methods(), offered())}
                      action={
                        <Show when={row.providerId !== 'credential' && row.canDisconnect}>
                          {action(text('disconnect', { name: nameOf(row.providerId) }), {
                            action: 'disconnect',
                            method: row,
                          })}
                        </Show>
                      }
                    />
                  )}
                </For>
                <Show when={methods().magicLink}>
                  <SettingsRow name={text('mailLink')} line={text('mailLinkLine')} />
                </Show>
              </SettingsList>
            </section>
            <Show when={connectable().length > 0}>
              <section class={styles.group} aria-labelledby="available-methods">
                <h2 id="available-methods">{text('connectProvider')}</h2>
                <p class={styles.lead}>{text('sameAddress')}</p>
                <SettingsList label={text('connectProvider')}>
                  <For each={connectable()}>
                    {(id) => (
                      <SettingsRow
                        name={nameOf(id)}
                        action={action(
                          text('connect'),
                          { action: 'connect', provider: id },
                          text('connectNamed', { name: nameOf(id) }),
                        )}
                      />
                    )}
                  </For>
                </SettingsList>
              </section>
            </Show>
          </>
        )}
      </Show>
    </div>
  );
}
