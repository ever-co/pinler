// SPDX-License-Identifier: Apache-2.0
// Integration keys: a key for REST and MCP clients, shown once, and the keys issued before, in the words of the old page.
import { useFrame } from '@ever-pinler/contract-feature/view';
import { Icon, SettingsList, SettingsRow } from '@ever-pinler/kit-ui';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { accountCall, SignInError } from '@ever-pinler/runtime-web-client';
import { createSignal, For, Match, onCleanup, Show, Switch } from 'solid-js';
import styles from './account.module.css';
import { text } from './texts/texts.ts';
import { UtcTime } from './utc-time.tsx';

type Scope = 'read' | 'research';

interface KeyRecord {
  id: string;
  name: string;
  scope: Scope;
  createdAt: string;
  expiresAt: string;
  revokedAt: string | null;
}

interface Issued {
  id: string;
  name: string;
  value: string;
}

interface NewKey {
  name: string;
  scope: Scope;
  expiresInDays: number;
}

const key = ['identity', 'integration-keys'];

function codeOf(error: unknown): string | undefined {
  if (!(error instanceof SignInError)) return undefined;
  if (error.status === 401) return 'expired';
  return error.code;
}

function isIssued(answer: unknown): answer is { key: string; record: KeyRecord } {
  if (!answer || typeof answer !== 'object') return false;
  const { key: value, record } = answer as Record<string, unknown>;
  return typeof value === 'string' && !!record && typeof (record as KeyRecord).id === 'string';
}

/** What went wrong, in the words of the old page. */
function Problem(props: { error: unknown; onSignOut: () => void }) {
  return (
    <div role="alert" class="notice error">
      <Switch fallback={text('keysFailed')}>
        <Match when={codeOf(props.error) === 'expired'}>
          {text('sessionExpired')} <a href="/account/integration-keys">{text('signInAgain')}</a> {text('toManageKeys')}
        </Match>
        <Match when={codeOf(props.error) === 'SESSION_NOT_FRESH'}>
          {text('signInBeforeKeys')}{' '}
          <button type="button" class="text-button" onClick={() => props.onSignOut()}>
            {text('signOutToContinue')}
          </button>
        </Match>
      </Switch>
    </div>
  );
}

/** The new key, once, in a field that hides it. Leaving the page forgets it. */
function Reveal(props: { issued: Issued; onDone: () => void }) {
  const [visible, setVisible] = createSignal(false);
  const [feedback, setFeedback] = createSignal('');
  let field: HTMLInputElement | undefined;
  async function copy() {
    try {
      await navigator.clipboard.writeText(props.issued.value);
      setFeedback(text('keyCopied'));
    } catch {
      // A browser copies nothing out of a password field, so the key shows and is selected for copying by hand.
      setVisible(true);
      requestAnimationFrame(() => {
        field?.focus();
        field?.select();
      });
      setFeedback(text('copyByHand'));
    }
  }
  return (
    <section class={`panel ${styles.panel}`} aria-labelledby="issued-key">
      <h2 id="issued-key">{text('saveKey')}</h2>
      <p id="key-once">
        {text('onlyTimeBefore')}
        <strong>{props.issued.name}</strong>
        {text('onlyTimeAfter')}
      </p>
      <label class={styles.secretField}>
        {text('newKey')}
        <input
          ref={(element) => {
            field = element;
          }}
          class={styles.secret}
          type={visible() ? 'text' : 'password'}
          autofocus
          aria-describedby="key-once"
          readonly
          value={props.issued.value}
          autocomplete="off"
          spellcheck={false}
        />
      </label>
      <div class={styles.controls}>
        <button type="button" class="primary" onClick={() => void copy()}>
          <Icon name="copy" />
          {text('copyKey')}
        </button>
        <button type="button" aria-pressed={visible() ? 'true' : 'false'} onClick={() => setVisible(!visible())}>
          {visible() ? text('hideKey') : text('showKey')}
        </button>
        <button type="button" onClick={() => props.onDone()}>
          {text('done')}
        </button>
      </div>
      <Show when={feedback()}>
        <p role="status">{feedback()}</p>
      </Show>
    </section>
  );
}

function CreateForm(props: { blocked: boolean; working: boolean; onCreate: (input: NewKey) => void }) {
  const [scope, setScope] = createSignal<Scope>('read');
  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (props.blocked) return;
    const form = event.currentTarget as HTMLFormElement;
    const data = new FormData(form);
    const name = String(data.get('name') ?? '').trim();
    const field = form.elements.namedItem('name') as HTMLInputElement;
    if (!name) {
      field.setCustomValidity(text('enterKeyName'));
      field.reportValidity();
      return;
    }
    props.onCreate({ name, scope: scope(), expiresInDays: Number(data.get('days')) });
  }
  return (
    <section class={`panel ${styles.panel}`} aria-labelledby="create-key">
      <h2 id="create-key">{text('createKey')}</h2>
      <p>{text('createKeyLead')}</p>
      <form class={styles.form} onSubmit={submit}>
        <label>
          {text('keyName')}
          <input
            name="name"
            required
            maxlength="80"
            autocomplete="off"
            placeholder={text('keyNameExample')}
            onInput={(event) => event.currentTarget.setCustomValidity('')}
          />
        </label>
        <div class={styles.fields}>
          <label>
            {text('access')}
            <select
              value={scope()}
              aria-describedby="key-access"
              onChange={(event) => setScope(event.currentTarget.value as Scope)}
            >
              <option value="read">{text('readOnly')}</option>
              <option value="research">{text('research')}</option>
            </select>
          </label>
          <label>
            {text('expiresInDays')}
            <input type="number" name="days" value="90" min="1" max="365" step="1" required />
          </label>
        </div>
        <p id="key-access" class={styles.lead}>
          {scope() === 'read' ? text('readOnlyLine') : text('researchLine')}
        </p>
        <div>
          <button type="submit" class="primary" disabled={props.blocked}>
            {props.working ? text('creating') : text('createKeyButton')}
          </button>
        </div>
      </form>
    </section>
  );
}

function KeyLine(props: { entry: KeyRecord }) {
  const hasExpired = () => Date.parse(props.entry.expiresAt) <= Date.now();
  return (
    <span class={styles.dates}>
      {props.entry.scope === 'read' ? text('readOnly') : text('research')}
      {' · '}
      {text('created')} <UtcTime value={props.entry.createdAt} />
      {' · '}
      {hasExpired() ? text('expired') : text('expires')} <UtcTime value={props.entry.expiresAt} />
      <Show when={props.entry.revokedAt}>
        {(revokedAt) => (
          <>
            {' · '}
            {text('revoked')} <UtcTime value={revokedAt()} />
          </>
        )}
      </Show>
    </span>
  );
}

/** Integration keys. */
export default function IntegrationKeys() {
  const frame = useFrame();
  const cache = useCache();
  const [issued, setIssued] = createSignal<Issued>();
  const [confirming, setConfirming] = createSignal<string>();
  const [notice, setNotice] = createSignal('');
  const forget = () => setIssued(undefined);
  window.addEventListener('pagehide', forget);
  onCleanup(() => window.removeEventListener('pagehide', forget));
  const list = query(() => ({ key, read: () => accountCall<KeyRecord[]>('integration-keys'), freshFor: 0 }));
  const create = mutation<NewKey>({
    onStart: () => {
      setNotice('');
      setConfirming(undefined);
    },
    run: async (input) => {
      const answer: unknown = await accountCall('create-integration-key', { ...input });
      if (!isIssued(answer)) throw new Error(text('invalidKeyResponse'));
      // The key stays in this page only: the cache keeps the record without it.
      setIssued({ id: answer.record.id, name: answer.record.name, value: answer.key });
      await cache.invalidate(key);
    },
  });
  const revoke = mutation<KeyRecord>({
    onStart: () => setNotice(''),
    run: async (entry) => {
      await accountCall('revoke-integration-key', { id: entry.id });
      if (issued()?.id === entry.id) forget();
      setConfirming(undefined);
      setNotice(text('keyRevoked', { name: entry.name }));
      await cache.invalidate(key);
    },
  });
  const error = () => create.error() ?? revoke.error() ?? list.error();
  const isBlocked = () => {
    const code = codeOf(error());
    return create.working() || revoke.working() || code === 'expired' || code === 'SESSION_NOT_FRESH';
  };
  const canRevoke = (entry: KeyRecord) =>
    !entry.revokedAt && Date.parse(entry.expiresAt) > Date.now() && confirming() !== entry.id;
  return (
    <div class={styles.page}>
      <Show when={error()}>{(found) => <Problem error={found()} onSignOut={() => frame.signOut()} />}</Show>
      <Show when={notice()}>
        <p role="status" class="notice">
          {notice()}
        </p>
      </Show>
      <Show
        when={issued()}
        keyed
        fallback={
          <CreateForm
            blocked={isBlocked()}
            working={create.working()}
            onCreate={(input) => {
              revoke.reset();
              create.start(input);
            }}
          />
        }
      >
        {(shown) => <Reveal issued={shown} onDone={forget} />}
      </Show>
      <section class={styles.group} aria-labelledby="existing-keys">
        <h2 id="existing-keys">{text('issuedKeys')}</h2>
        <Switch>
          <Match when={list.data()}>
            {(entries) => (
              <Show when={entries().length > 0} fallback={<p class="muted">{text('noKeys')}</p>}>
                <SettingsList label={text('issuedKeys')}>
                  <For each={entries()}>
                    {(entry) => (
                      <SettingsRow
                        icon="key-round"
                        name={entry.name}
                        line={<KeyLine entry={entry} />}
                        action={
                          <Show
                            when={confirming() === entry.id}
                            fallback={
                              <Show when={canRevoke(entry)}>
                                <button
                                  type="button"
                                  aria-label={text('revokeNamed', { name: entry.name })}
                                  disabled={isBlocked()}
                                  onClick={() => {
                                    setConfirming(entry.id);
                                    setNotice('');
                                  }}
                                >
                                  {text('revoke')}
                                </button>
                              </Show>
                            }
                          >
                            <span class={styles.confirm}>
                              <span>{text('revokeStops')}</span>
                              <button
                                type="button"
                                disabled={isBlocked()}
                                onClick={() => {
                                  create.reset();
                                  revoke.start(entry);
                                }}
                              >
                                {text('confirmRevocation')}
                              </button>
                              <button type="button" onClick={() => setConfirming(undefined)}>
                                {text('cancel')}
                              </button>
                            </span>
                          </Show>
                        }
                      />
                    )}
                  </For>
                </SettingsList>
              </Show>
            )}
          </Match>
          <Match when={list.failed()}>
            <div>
              <button type="button" onClick={() => list.readAgain()}>
                {text('tryAgain')}
              </button>
            </div>
          </Match>
          <Match when={true}>
            <p role="status" class="muted">
              {text('keysLoading')}
            </p>
          </Match>
        </Switch>
      </section>
    </div>
  );
}
