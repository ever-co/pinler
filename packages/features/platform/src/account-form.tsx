// SPDX-License-Identifier: Apache-2.0
import { Dialog, ErrorMessage, Field, focusFirstProblem } from '@ever-pinler/kit-ui';
import {
  type AccountField,
  type AccountForm as AccountFields,
  type Plugin,
  removePluginAccount,
  savePluginAccount,
} from '@ever-pinler/runtime-api-client/platform';
import { mutation } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createEffect, createSignal, For, Show } from 'solid-js';
import { accountChanges, setsThatAreEnough } from './form-values.ts';
import { useParts } from './parts.ts';
import styles from './platform.module.css';
import { problemOf } from './problems.ts';
import { text } from './texts/texts.ts';

type Outcome = 'savedAccount' | 'nothingChanged' | 'removedAccount';

interface AccountFormProps {
  plugin: Plugin;
  fields: AccountFields;
}

function RemoveAccount(props: { plugin: Plugin; onRemoved: (plugin: Plugin) => void }) {
  const [isAsking, setIsAsking] = createSignal(false);
  const remove = mutation({
    run: () => removePluginAccount({ path: { id: props.plugin.id } }),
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
        title={text('removeTitle', { title: props.plugin.title })}
        description={text('removeHint', { title: props.plugin.title })}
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

/**
 * The credentials of a plugin. A secret goes to the server and is never read back, so the page only knows that it is
 * there. What a person types stays in the fields: it is kept nowhere else, and it is gone once it is saved.
 */
export function AccountForm(props: AccountFormProps) {
  let form: HTMLFormElement | undefined;
  const parts = useParts();
  const [outcome, setOutcome] = createSignal<Outcome>();
  const told = () => {
    const done = outcome();
    return done && text(done);
  };
  const isFilled = (field: AccountField) => props.plugin.account?.filled.includes(field.name) ?? false;

  const noteOf = (field: AccountField) => {
    if (field.secret && isFilled(field)) return text('secretSaved');
    const isPartOfASet = props.fields.anyOf.some((names) => names.includes(field.name));
    if (field.required || isPartOfASet) return undefined;
    return text('optional');
  };
  function keep(plugin: Plugin, done: Outcome) {
    parts.keepPlugin(plugin);
    form?.reset();
    setOutcome(done);
  }
  const save = mutation({
    run: async () => {
      const fields = accountChanges(props.fields, props.plugin.account, new FormData(form));
      if (Object.keys(fields).length === 0) return undefined;
      return savePluginAccount({ path: { id: props.plugin.id }, body: { fields } });
    },
    onDone: (plugin) => {
      if (plugin) keep(plugin, 'savedAccount');
      else setOutcome('nothingChanged');
    },
  });
  createEffect(save.error, (error) => {
    if (error && form) focusFirstProblem(form);
  });
  // The button that had the focus goes away together with the account.
  createEffect(
    () => props.plugin.account === null,
    (isGone) => {
      if (isGone && outcome() === 'removedAccount') form?.querySelector('input')?.focus();
    },
  );
  return (
    <form
      ref={(element) => {
        form = element;
      }}
      autocomplete="off"
      onInput={() => setOutcome(undefined)}
      onSubmit={(event) => {
        event.preventDefault();
        save.start();
      }}
    >
      <div>
        <h4>{text('account')}</h4>
        <Show when={props.plugin.account}>
          {(account) => <p>{text('accountSaved', { time: displayTime(account().savedAt) })}</p>}
        </Show>
      </div>
      <Show when={setsThatAreEnough(props.fields).length > 0}>
        <div>
          <p>{text('accountSets')}</p>
          <ul class={styles.sets}>
            <For each={setsThatAreEnough(props.fields)}>{(set) => <li>{set}</li>}</For>
          </ul>
        </div>
      </Show>
      <For each={props.fields.fields} keyed={(field) => field.name}>
        {(field) => (
          <Field label={field().label} note={noteOf(field())} problem={problemOf(save.error(), field().name)}>
            {(control) => (
              <input
                id={control.id}
                name={field().name}
                type={field().secret ? 'password' : 'text'}
                defaultValue={props.plugin.account?.shown[field().name] ?? ''}
                required={field().required && !isFilled(field())}
                autocomplete={field().secret ? 'new-password' : 'off'}
                spellcheck={false}
                aria-describedby={control.describedBy}
                aria-invalid={control.invalid}
              />
            )}
          </Field>
        )}
      </For>
      <ErrorMessage error={save.error()} />
      <div class={styles.actions}>
        <button type="submit" class="primary" disabled={save.working()}>
          {text('saveAccount')}
        </button>
        <Show when={props.plugin.account}>
          <RemoveAccount plugin={props.plugin} onRemoved={(plugin) => keep(plugin, 'removedAccount')} />
        </Show>
        <span role="status">{told()}</span>
      </div>
    </form>
  );
}
