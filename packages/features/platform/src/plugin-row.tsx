// SPDX-License-Identifier: Apache-2.0
import { Status } from '@ever-pinler/kit-ui';
import { type Plugin, switchPlugin } from '@ever-pinler/runtime-api-client/platform';
import { createSignal, Show, untrack } from 'solid-js';
import { AccountForm } from './account-form.tsx';
import { MoreAccounts } from './more-accounts.tsx';
import { PartRow } from './part-row.tsx';
import { type PluginState, stateOf } from './part-state.ts';
import { useParts } from './parts.ts';
import styles from './platform.module.css';
import { SettingsForm } from './settings-form.tsx';
import { text } from './texts/texts.ts';

interface ShownState {
  /** The name that gives it a colour. */
  status: string;
  label: 'checking' | 'checkFailed' | 'needsSetup' | 'ready';
}

const shownAs: Record<Exclude<PluginState, 'off'>, ShownState> = {
  checking: { status: 'running', label: 'checking' },
  'check-failed': { status: 'failed', label: 'checkFailed' },
  'needs-setup': { status: 'waiting', label: 'needsSetup' },
  ready: { status: 'ready', label: 'ready' },
};

function PluginStatus(props: { plugin: Plugin }) {
  const shown = () => {
    const state = stateOf(props.plugin);
    return state === 'off' ? undefined : shownAs[state];
  };
  // What the check found is said beside the state it led to, whether it passed or failed.
  const found = () => {
    if (!shown()) return undefined;
    return props.plugin.check?.message;
  };
  return (
    <div class={styles.note} role="status">
      <Show when={shown()}>{(state) => <Status status={state().status} label={text(state().label)} />}</Show>
      <Show when={found()}>{(message) => <p>{message()}</p>}</Show>
    </div>
  );
}

function OperatorsAccount(props: { plugin: Plugin }) {
  return (
    <Show when={props.plugin.usesOperatorsAccount}>
      <p class={styles.note}>{props.plugin.accountForm ? text('operatorsAccountOrOwn') : text('operatorsAccount')}</p>
    </Show>
  );
}

/** What can be filled in. It is drawn when a person opens it, or at once when a link leads to this plugin. */
function SetUp(props: { plugin: Plugin; isOpen: boolean }) {
  const [isOpen, setIsOpen] = createSignal(untrack(() => props.isOpen));
  return (
    <details class={styles.below} open={isOpen()} onToggle={(event) => setIsOpen(event.currentTarget.open)}>
      <summary>{text('setUp', { title: props.plugin.title })}</summary>
      <Show when={isOpen()}>
        <div class={`settings-editor ${styles.forms}`}>
          <Show when={props.plugin.accountForm}>
            {(fields) => (
              <>
                <AccountForm plugin={props.plugin} fields={fields()} />
                <MoreAccounts plugin={props.plugin} fields={fields()} />
              </>
            )}
          </Show>
          <Show when={props.plugin.settingsForm.length > 0}>
            <SettingsForm plugin={props.plugin} />
          </Show>
          <p class="optional">{text('version', { version: props.plugin.version })}</p>
        </div>
      </Show>
    </details>
  );
}

export function PluginRow(props: { plugin: Plugin }) {
  const parts = useParts();
  const id = () => `plugin-${props.plugin.id}`;
  const isLinked = window.location.hash === `#${untrack(id)}`;
  const hasSomethingToFillIn = () => props.plugin.accountForm !== null || props.plugin.settingsForm.length > 0;

  async function change(on: boolean) {
    parts.pluginSwitched(await switchPlugin({ path: { id: props.plugin.id }, body: { on } }));
  }
  return (
    <PartRow part={props.plugin} id={id()} mayChange={parts.mayChange()} onSwitch={change}>
      <PluginStatus plugin={props.plugin} />
      <Show when={props.plugin.fake}>
        <p class={styles.note}>{text('fake')}</p>
      </Show>
      <OperatorsAccount plugin={props.plugin} />
      <Show when={parts.mayChange() && hasSomethingToFillIn()}>
        <SetUp plugin={props.plugin} isOpen={isLinked} />
      </Show>
    </PartRow>
  );
}
