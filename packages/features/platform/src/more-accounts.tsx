// SPDX-License-Identifier: Apache-2.0
import { Dialog, ErrorMessage, Field, focusFirstProblem } from '@ever-pinler/kit-ui';
import {
  type AccountForm as AccountFields,
  addPluginAccount,
  type MoreAccount,
  type Plugin,
  removePluginMoreAccount,
} from '@ever-pinler/runtime-api-client/platform';
import { mutation } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createEffect, createSignal, For, Show } from 'solid-js';
import { accountChanges } from './form-values.ts';
import { useParts } from './parts.ts';
import styles from './platform.module.css';
import { problemOf } from './problems.ts';
import { text } from './texts/texts.ts';

interface MoreAccountsProps {
  plugin: Plugin;
  fields: AccountFields;
}

function RemoveMoreAccount(props: { plugin: Plugin; account: MoreAccount; onRemoved: (plugin: Plugin) => void }) {
  const [isAsking, setIsAsking] = createSignal(false);
  const remove = mutation({
    run: () => removePluginMoreAccount({ path: { id: props.plugin.id, accountId: props.account.id } }),
    onDone: (plugin: Plugin) => {
      setIsAsking(false);
      props.onRemoved(plugin);
    },
  });
  function ask() {
    remove.reset();
    setIsAsking(true);
  }
  return (
    <>
      <button type="button" onClick={ask}>
        {text('removeAccount')}
      </button>
      <Dialog
        open={isAsking()}
        onOpenChange={setIsAsking}
        title={text('removeMoreTitle', { label: props.account.label })}
        description={text('removeMoreHint')}
        closeLabel={text('close')}
      >
        <ErrorMessage error={remove.error()} />
        <div class={styles.actions}>
          <button type="button" class="primary" disabled={remove.working()} onClick={() => remove.start()}>
            {text('removeAccount')}
          </button>
          <button type="button" onClick={() => setIsAsking(false)}>
            {text('keep')}
          </button>
        </div>
      </Dialog>
    </>
  );
}

/** The form of a new account: its label and its fields, all empty. What a person types is kept nowhere else. */
function AddAccount(props: MoreAccountsProps & { onAdded: (plugin: Plugin) => void; onCancel: () => void }) {
  let form: HTMLFormElement | undefined;
  const add = mutation({
    run: () => {
      const entered = new FormData(form);
      const label = String(entered.get('label') ?? '').trim();
      const fields = accountChanges(props.fields, null, entered);
      return addPluginAccount({ path: { id: props.plugin.id }, body: { label, fields } });
    },
    onDone: (plugin: Plugin) => props.onAdded(plugin),
  });
  createEffect(add.error, (error) => {
    if (error && form) focusFirstProblem(form);
  });
  return (
    <form
      ref={(element) => {
        form = element;
      }}
      class={styles.more}
      autocomplete="off"
      onSubmit={(event) => {
        event.preventDefault();
        add.start();
      }}
    >
      <Field label={text('accountLabel')} note={text('accountLabelNote')} problem={problemOf(add.error(), 'label')}>
        {(control) => (
          <input
            id={control.id}
            name="label"
            type="text"
            required
            maxlength={200}
            spellcheck={false}
            aria-describedby={control.describedBy}
            aria-invalid={control.invalid}
          />
        )}
      </Field>
      <For each={props.fields.fields} keyed={(field) => field.name}>
        {(field) => (
          <Field label={field().label} problem={problemOf(add.error(), field().name)}>
            {(control) => (
              <input
                id={control.id}
                name={field().name}
                type={field().secret ? 'password' : 'text'}
                required={field().required}
                autocomplete={field().secret ? 'new-password' : 'off'}
                spellcheck={false}
                aria-describedby={control.describedBy}
                aria-invalid={control.invalid}
              />
            )}
          </Field>
        )}
      </For>
      <ErrorMessage error={add.error()} />
      <div class={styles.actions}>
        <button type="submit" class="primary" disabled={add.working()}>
          {text('saveAccount')}
        </button>
        <button type="button" onClick={() => props.onCancel()}>
          {text('cancel')}
        </button>
      </div>
    </form>
  );
}

/**
 * The accounts of a plugin beside the first one, such as one per client. A page that reads with the plugin asks which
 * of them to use. Their secrets go to the server and are never read back.
 */
export function MoreAccounts(props: MoreAccountsProps) {
  const parts = useParts();
  const [isAdding, setIsAdding] = createSignal(false);
  const [told, setTold] = createSignal<string>();
  function keep(plugin: Plugin, said: string) {
    parts.keepPlugin(plugin);
    setIsAdding(false);
    setTold(said);
  }
  return (
    <section class={styles.more} aria-labelledby={`more-${props.plugin.id}`}>
      <div>
        <h4 id={`more-${props.plugin.id}`}>{text('moreAccounts')}</h4>
        <p>{text('moreAccountsHint', { title: props.plugin.title })}</p>
      </div>
      <Show when={props.plugin.moreAccounts.length > 0}>
        <ul class={styles.accounts}>
          <For each={props.plugin.moreAccounts} keyed={(account) => account.id}>
            {(account) => (
              <li>
                <span>
                  {account().label}
                  <span class={styles.saved}>{text('moreAccountSaved', { time: displayTime(account().account.savedAt) })}</span>
                </span>
                <RemoveMoreAccount plugin={props.plugin} account={account()} onRemoved={(plugin) => keep(plugin, text('removedAccount'))} />
              </li>
            )}
          </For>
        </ul>
      </Show>
      <Show
        when={isAdding()}
        fallback={
          <div class={styles.actions}>
            <button
              type="button"
              onClick={() => {
                setTold(undefined);
                setIsAdding(true);
              }}
            >
              {text('addAccount')}
            </button>
            <span role="status">{told()}</span>
          </div>
        }
      >
        <AddAccount
          plugin={props.plugin}
          fields={props.fields}
          onAdded={(plugin) => keep(plugin, text('addedAccount'))}
          onCancel={() => setIsAdding(false)}
        />
      </Show>
    </section>
  );
}
