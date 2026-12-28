// SPDX-License-Identifier: Apache-2.0
// The GitHub account of the workspace: its row on the providers page, and the button that sends an approved list
// entry with it. A person pastes the token; an agent never handles it.
import { createMayChange, ForOwners, useFrame } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Link, Status, useFragmentTarget } from '@ever-pinler/kit-ui';
import {
  connectGitHub,
  disconnectGitHub,
  getGitHubConnection,
  type GitHubConnection,
  sendSubmission,
  type SubmissionDetail,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createSignal, Show } from 'solid-js';
import { Sentence } from './parts.tsx';
import styles from './submissions.module.css';
import { text } from './texts/texts.ts';

const connectionKey = ['submissions', 'github-connection'] as const;
const providersPage = '/providers';
const rowId = 'provider-github';
const tokenPage = 'https://github.com/settings/tokens/new?scopes=public_repo&description=Ever%20Pinler';

function readConnection() {
  return query(() => ({ key: connectionKey, read: (signal) => getGitHubConnection({ signal }) }));
}

/** The row "GitHub" on the providers page. A link to `#provider-github` opens it and puts the focus on it. */
export default function GitHubAccountRow() {
  const connection = readConnection();
  const isLinked = window.location.hash === `#${rowId}`;
  const [isOpen, setIsOpen] = createSignal(isLinked);
  useFragmentTarget(rowId, connection.data);
  const connected = () => connection.data()?.connected ?? false;
  const isOwner = createMayChange('owner');
  return (
    <section class="panel" aria-label={text('github')}>
      <article id={rowId} class={`plan-item provider-row ${styles.githubRow}`} tabindex="-1">
        <div class="provider-heading">
          <div>
            <h3>{text('github')}</h3>
            <p>{text('githubSummary')}</p>
          </div>
          <Show when={connection.data()}>
            <Show when={connected()} fallback={<Status status="waiting" label={text('setupRequired')} />}>
              <Status status="ready" label={text('ready')} />
            </Show>
          </Show>
        </div>
        <ErrorMessage error={connection.error()} />
        <Show when={isOwner() || connected()}>
          <details open={isOpen()} onToggle={(event) => setIsOpen(event.currentTarget.open)}>
            <summary>{text(isOwner() ? 'manageGitHub' : 'settingsOfGitHub')}</summary>
            <Show when={isOpen() && connection.data()}>{(found) => <GitHubAccountEditor connection={found()} />}</Show>
          </details>
        </Show>
      </article>
    </section>
  );
}

function GitHubAccountEditor(props: { connection: GitHubConnection }) {
  const cache = useCache();
  const [confirming, setConfirming] = createSignal(false);
  const keep = (current: GitHubConnection) => {
    cache.write(connectionKey, current);
    setConfirming(false);
  };
  const connect = mutation({ run: (token: string) => connectGitHub({ body: { token } }), onDone: keep });
  const disconnect = mutation({ run: () => disconnectGitHub(), onDone: keep });
  const busy = () => connect.working() || disconnect.working();
  return (
    <Show when={props.connection.connected} fallback={<ConnectForm connection={props.connection} connect={connect} />}>
      <div class="settings-editor">
        <p>
          <Sentence words={(place) => text('connectedAs', { login: place, since: sinceOf(props.connection.connectedAt) })}>
            <strong>{props.connection.login}</strong>
          </Sentence>
        </p>
        <ForOwners>
          <Show
            when={confirming()}
            fallback={
              <button type="button" onClick={() => setConfirming(true)}>
                {text('disconnectGitHub')}
              </button>
            }
          >
            <div class="disconnect-confirm">
              <p>{text('forgetGitHub')}</p>
              <div class="actions">
                <button type="button" disabled={busy()} onClick={() => disconnect.start()}>
                  {text('confirmDisconnect')}
                </button>
                <button type="button" disabled={busy()} onClick={() => setConfirming(false)}>
                  {text('cancel')}
                </button>
              </div>
            </div>
          </Show>
        </ForOwners>
        <ErrorMessage error={disconnect.error()} />
      </div>
    </Show>
  );
}

function sinceOf(connectedAt: string | null) {
  if (!connectedAt) return '';
  return ` ${text('since', { time: displayTime(connectedAt) })}`;
}

interface Connect {
  start(token: string): void;
  working(): boolean;
  error(): unknown;
}

function ConnectForm(props: { connection: GitHubConnection; connect: Connect }) {
  const off = () => props.connect.working() || !props.connection.storageAvailable;
  return (
    <form
      method="post"
      class="settings-editor"
      autocomplete="off"
      onSubmit={(event) => {
        event.preventDefault();
        const input = event.currentTarget.elements.namedItem('token');
        if (!(input instanceof HTMLInputElement)) return;
        const token = input.value.trim();
        // The token leaves the page in the request only, never in the field.
        input.value = '';
        if (token) props.connect.start(token);
      }}
    >
      <p>{text('githubForks')}</p>
      <p class="muted">
        <Sentence words={(place) => text('classicTokenNote', { link: place })}>
          <a class="text-link" href={tokenPage} target="_blank" rel="noopener noreferrer">
            {text('createClassicToken')}
          </a>
        </Sentence>
      </p>
      <Show when={!props.connection.storageAvailable}>
        <p class="notice">{text('noSealingKey')}</p>
      </Show>
      <label>
        {text('classicToken')}
        <input name="token" type="password" autocomplete="new-password" spellcheck={false} disabled={off()} />
      </label>
      <button type="submit" class="primary" disabled={off()}>
        {text('connectGitHub')}
      </button>
      <ErrorMessage error={props.connect.error()} />
    </form>
  );
}

/** Only for a list that lets Pinler open the pull request, with the account a person connected on the providers page. */
export function SendFromAccount(props: { project: string; item: SubmissionDetail; onChanged: () => Promise<void> }) {
  const frame = useFrame();
  // The providers page comes with its own feature; without it the sentence names the step without a link.
  const hasProvidersPage = () => frame.features().routes.some(({ entry }) => entry.path === providersPage);
  const connection = readConnection();
  const sending = () => {
    const account = connection.data();
    return account?.sendingOff ? undefined : account;
  };
  const send = mutation({
    run: () => sendSubmission({ path: { id: props.project, submissionId: props.item.id } }),
    onDone: () => props.onChanged(),
  });
  const label = (login: string) => text(props.item.state === 'uncertain' ? 'tryAgainFrom' : 'sendFrom', { login });
  return (
    <>
      <ErrorMessage error={connection.error()} />
      <Show when={connection.data()?.sendingOff}>{(why) => <p class={styles.muted}>{why()}</p>}</Show>
      <Show when={sending()}>
        {(account) => (
          <Show
            when={account().connected && account().login}
            fallback={
              <p class={styles.muted}>
                <Sentence words={(place) => text('listLetsPinlerSend', { link: place })}>
                  <Show when={hasProvidersPage()} fallback={text('connectAccount')}>
                    <Link class="text-link" href={`${providersPage}#${rowId}`}>
                      {text('connectAccount')}
                    </Link>
                  </Show>
                </Sentence>
              </p>
            }
          >
            {(login) => (
              <div class={styles.account}>
                <p class={styles.muted}>{text('pinlerForksWith', { login: login() })}</p>
                <div class={`actions ${styles.actions}`}>
                  <button type="button" class="primary" disabled={send.working()} onClick={() => send.start()}>
                    {label(login())}
                  </button>
                </div>
                <ErrorMessage error={send.error()} />
              </div>
            )}
          </Show>
        )}
      </Show>
    </>
  );
}
