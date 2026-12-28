// SPDX-License-Identifier: Apache-2.0
// One provider of the workspace: its name, what it does and its state, and below them its settings. A secret goes to
// the server and is never read back, so the page only knows that it is there.
import { sharedKeys } from '@ever-pinler/contract-feature';
import { createMayChange, ForOwners } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Field, Status } from '@ever-pinler/kit-ui';
import {
  type ConnectionsCredentialField,
  type ConnectionsProvider,
  type ConnectionsProviderSettings,
  checkProvider,
  disconnectProvider,
  getProviderSettings,
  patchProviderSettings,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show, untrack } from 'solid-js';
import { canDisconnect, changedCredentials, noteOf, statusOf } from './providers.ts';
import { text } from './texts/texts.ts';

const knownOperations = [
  'audit',
  'keywords',
  'rank',
  'local-grid',
  'backlinks',
  'domain',
  'answers',
  'market-sources',
  'market-history',
  'performance',
  'traffic',
  'videos',
] as const;
type KnownOperation = (typeof knownOperations)[number];
const isKnown = (id: string): id is KnownOperation => (knownOperations as readonly string[]).includes(id);
const operationName = (id: string) => (isKnown(id) ? text(`operation.${id}`) : id.replaceAll('-', ' '));

const settingsKey = (id: string) => [sharedKeys.providerSettings, id] as const;
const providersKey = [sharedKeys.providers] as const;

/** The line under the name: the research it offers, or what it does. */
function detailOf(provider: ConnectionsProvider) {
  if (provider.kind === 'research') return provider.capabilities.map(operationName).join(' · ');
  if (provider.kind === 'writing') return text('writesArticles');
  return provider.summary;
}

const shownStatus = { disabled: 'disabled', ready: 'ready', setupRequired: 'waiting' } as const;

export function ProviderRow(props: { provider: ConnectionsProvider }) {
  const rowId = () => `provider-${props.provider.id}`;
  const isLinked = untrack(() => window.location.hash === `#${rowId()}`);
  const [isOpen, setIsOpen] = createSignal(isLinked);
  const isOwner = createMayChange('owner');
  const status = () => statusOf(props.provider);
  return (
    <article id={rowId()} class="plan-item provider-row" tabindex="-1">
      <div class="provider-heading">
        <div>
          <h3>{props.provider.name}</h3>
          <p>{detailOf(props.provider)}</p>
        </div>
        <Status status={shownStatus[status()]} label={text(status())} />
      </div>
      <details open={isOpen()} onToggle={(event) => setIsOpen(event.currentTarget.open)}>
        <summary>{text(isOwner() ? 'manage' : 'settingsOf', { name: props.provider.name })}</summary>
        <Show when={isOpen()}>
          <Settings provider={props.provider} />
        </Show>
      </details>
    </article>
  );
}

function Settings(props: { provider: ConnectionsProvider }) {
  const id = () => props.provider.id;
  const settings = query(() => ({
    key: settingsKey(id()),
    read: (signal) => getProviderSettings({ path: { providerId: id() }, signal }),
  }));
  return (
    <>
      <ErrorMessage error={settings.error()} />
      <Show when={settings.pending()}>
        <p role="status">{text('loadingSettings')}</p>
      </Show>
      <Show when={settings.data()}>{(found) => <SettingsEditor settings={found()} />}</Show>
    </>
  );
}

type Outcome = 'saved' | 'nothingChanged' | 'disconnected';

/** What is saved, for somebody who may not change it. A secret only says that it is there. */
function SavedSettings(props: { settings: ConnectionsProviderSettings }) {
  const valueOf = (field: ConnectionsCredentialField) => {
    if (field.secret && props.settings.storedKeys.includes(field.name)) return text('secretKept');
    return props.settings.values[field.name] || text('notSet');
  };
  return (
    <dl class="metadata">
      <For each={props.settings.credentialFields} keyed={(field) => field.name}>
        {(field) => (
          <div>
            <dt>{field().label}</dt>
            <dd>{valueOf(field())}</dd>
          </div>
        )}
      </For>
    </dl>
  );
}

function SettingsEditor(props: { settings: ConnectionsProviderSettings }) {
  const isOwner = createMayChange('owner');
  let form: HTMLFormElement | undefined;
  const cache = useCache();
  const [outcome, setOutcome] = createSignal<Outcome>();
  const [isAsking, setIsAsking] = createSignal(false);
  const path = () => ({ providerId: props.settings.providerId });
  async function keep(settings: ConnectionsProviderSettings, done?: Outcome) {
    cache.write(settingsKey(settings.providerId), settings);
    setIsAsking(false);
    setOutcome(done);
    await cache.invalidate(providersKey);
  }
  const patch = mutation({
    run: (body: { enabled?: boolean; credentials?: Record<string, string> }) => patchProviderSettings({ path: path(), body }),
    onStart: () => setOutcome(undefined),
    onDone: (settings, body) => keep(settings, body.credentials ? 'saved' : undefined),
  });
  const disconnect = mutation({
    run: () => disconnectProvider({ path: path() }),
    onStart: () => setOutcome(undefined),
    onDone: (settings) => keep(settings, 'disconnected'),
  });
  const check = mutation({
    run: () => checkProvider({ path: path() }),
    onStart: () => setOutcome(undefined),
    onDone: (settings) => keep(settings),
  });
  const busy = () => patch.working() || disconnect.working() || check.working();
  const takesKeys = () => props.settings.takesAccount && props.settings.credentialFields.length > 0;
  function save() {
    if (!form) return;
    const data = new FormData(form);
    const typed = (name: string) => String(data.get(name) ?? '');
    const credentials = changedCredentials(props.settings.credentialFields, props.settings.values, typed);
    // A secret leaves the page in the request only, never in the field.
    for (const field of props.settings.credentialFields.filter(({ secret }) => secret)) {
      const input = form.elements.namedItem(field.name);
      if (input instanceof HTMLInputElement) input.value = '';
    }
    if (Object.keys(credentials).length === 0) {
      setOutcome('nothingChanged');
      return;
    }
    patch.start({ credentials });
  }
  return (
    <div class="settings-editor">
      <div class="settings-activation">
        <p>{props.settings.enabled ? text('enabledHere') : text('disabledHere')}</p>
        <ForOwners>
          <button type="button" disabled={busy()} onClick={() => patch.start({ enabled: !props.settings.enabled })}>
            {props.settings.enabled ? text('disableProvider') : text('enableProvider')}
          </button>
        </ForOwners>
      </div>
      <Show when={props.settings.usesOperatorsAccount}>
        <p class="muted">{takesKeys() ? text('operatorsKeys') : text('operatorOnly')}</p>
      </Show>
      <Show when={props.settings.lacks}>{(sentence) => <p class="notice">{sentence()}</p>}</Show>
      <Show when={takesKeys()}>
        <Show when={isOwner()} fallback={<SavedSettings settings={props.settings} />}>
          <form
            ref={(element) => {
              form = element;
            }}
            autocomplete="off"
            onInput={() => setOutcome(undefined)}
            onSubmit={(event) => {
              event.preventDefault();
              save();
            }}
          >
            <Show when={!props.settings.storageAvailable}>
              <p class="notice">{text('noStorage')}</p>
            </Show>
            <For each={props.settings.credentialFields} keyed={(field) => field.name}>
              {(field) => (
                <CredentialInput field={field()} settings={props.settings} disabled={busy() || !props.settings.storageAvailable} />
              )}
            </For>
            <div class="actions">
              <button type="submit" class="primary" disabled={busy() || !props.settings.storageAvailable}>
                {text('saveSettings')}
              </button>
            </div>
          </form>
        </Show>
        <CheckLine settings={props.settings} checking={check.working()} disabled={busy()} onCheck={() => check.start()} />
      </Show>
      <ForOwners>
        <Show when={canDisconnect(props.settings)}>
          <Show
            when={isAsking()}
            fallback={
              <div class="actions">
                <button type="button" disabled={busy()} onClick={() => setIsAsking(true)}>
                  {text('disconnectProvider')}
                </button>
              </div>
            }
          >
            <div class="disconnect-confirm">
              <p>{text('disconnectQuestion')}</p>
              <div class="actions">
                <button type="button" disabled={busy()} onClick={() => disconnect.start()}>
                  {text('confirmDisconnect')}
                </button>
                <button type="button" disabled={busy()} onClick={() => setIsAsking(false)}>
                  {text('cancel')}
                </button>
              </div>
            </div>
          </Show>
        </Show>
      </ForOwners>
      <p role="status">{outcome() ? text(outcome() as Outcome) : ''}</p>
      <ErrorMessage error={patch.error() ?? disconnect.error() ?? check.error()} />
    </div>
  );
}

function CredentialInput(props: { field: ConnectionsCredentialField; settings: ConnectionsProviderSettings; disabled: boolean }) {
  const note = () => text(noteOf(props.field, props.settings.storedKeys));
  return (
    <Field label={props.field.label} note={note()}>
      {(control) => (
        <input
          id={control.id}
          name={props.field.name}
          type={props.field.secret ? 'password' : 'text'}
          defaultValue={props.field.secret ? '' : (props.settings.values[props.field.name] ?? '')}
          autocomplete={props.field.secret ? 'new-password' : 'off'}
          spellcheck={false}
          disabled={props.disabled}
          aria-describedby={control.describedBy}
        />
      )}
    </Field>
  );
}

const checkDot = { works: 'ready', refused: 'failed', unchecked: 'waiting' } as const;

/** What the last check of the saved keys found, and the button that asks the service again. */
function CheckLine(props: { settings: ConnectionsProviderSettings; checking: boolean; disabled: boolean; onCheck: () => void }) {
  const state = () => props.settings.check.state;
  const shown = () => {
    const current = state();
    return current === 'works' || current === 'refused' || current === 'unchecked' ? current : undefined;
  };
  const sentence = () => {
    const current = shown();
    if (!current) return '';
    if (current === 'refused') return props.settings.check.sentence ?? text('check.refused');
    return text(`check.${current}`);
  };
  return (
    <Show when={shown()}>
      {(current) => (
        <div class="actions">
          <Status status={checkDot[current()]} label={sentence()} />
          <ForOwners>
            <button type="button" class="text-button" disabled={props.disabled} onClick={() => props.onCheck()}>
              {props.checking ? text('checking') : text('checkKeys')}
            </button>
          </ForOwners>
        </div>
      )}
    </Show>
  );
}
