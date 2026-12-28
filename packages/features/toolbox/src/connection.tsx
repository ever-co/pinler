// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { createMayChange, ForEditors } from '@ever-pinler/contract-feature/view';
import { Dialog, ErrorMessage, Field, focusFirstProblem, Link, Status } from '@ever-pinler/kit-ui';
import { ApiError, type FieldProblem } from '@ever-pinler/runtime-api-client';
import {
  checkToolConnection,
  getToolConnection,
  removeToolConnection,
  setToolConnection,
  type ToolboxConnection,
  type ToolboxConnectionCheck,
  type ToolboxConnectionField,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { useParams } from '@solidjs/router';
import { createEffect, createSignal, For, Show } from 'solid-js';
import { idOf } from './addresses.ts';
import { connectionState } from './connections.tsx';
import { asBody } from './input.ts';
import { timeOf } from './parts.tsx';
import { costOf } from './result.tsx';
import { text } from './texts/texts.ts';
import styles from './toolbox.module.css';

const inputTypes: Record<string, string> = { origin: 'url', email: 'email' };

/**
 * What a save sends: every open field as typed, and a key only when one was typed, or `null` to take it away. A key
 * left out stays as it is kept.
 */
export function changesOf(fields: readonly ToolboxConnectionField[], form: FormData): Record<string, string | null> {
  const changes: Record<string, string | null> = {};
  for (const field of fields) {
    const given = String(form.get(field.id) ?? '').trim();
    if (!field.secret) {
      if (given !== '') changes[field.id] = given;
      continue;
    }
    if (given !== '') changes[field.id] = given;
    else if (form.get(`${field.id}.forget`) !== null) changes[field.id] = null;
  }
  return changes;
}

function problemOf(error: unknown, id: string) {
  const problems: readonly FieldProblem[] = error instanceof ApiError ? error.problems : [];
  return problems.find(({ path }) => path === `fields.${id}`)?.message;
}

function noteOf(field: ToolboxConnectionField) {
  if (field.secret) return field.kept ? text('keyKept') : text('keyNotKept');
  return field.optional ? text('optional') : undefined;
}

function OneField(props: { field: ToolboxConnectionField; error: unknown; disabled: boolean }) {
  const field = () => props.field;
  return (
    <div class={styles.field}>
      <Field label={field().label} note={noteOf(field())} help={field().help ?? undefined} problem={problemOf(props.error, field().id)}>
        {(control) => (
          <Show
            when={field().options.length > 0}
            fallback={
              <input
                id={control.id}
                name={field().id}
                type={field().secret ? 'password' : (inputTypes[field().format ?? ''] ?? 'text')}
                defaultValue={field().secret ? '' : (field().value ?? '')}
                placeholder={field().secret && field().kept ? text('keyPlaceholder') : undefined}
                autocomplete={field().secret ? 'new-password' : 'off'}
                spellcheck={false}
                disabled={props.disabled}
                aria-describedby={control.describedBy}
                aria-invalid={control.invalid}
              />
            }
          >
            <select id={control.id} name={field().id} disabled={props.disabled} aria-describedby={control.describedBy} aria-invalid={control.invalid}>
              <Show when={field().optional}>
                <option value="">{text('noChoice')}</option>
              </Show>
              <For each={field().options}>
                {(option) => (
                  <option value={option} defaultSelected={option === field().value}>
                    {option}
                  </option>
                )}
              </For>
            </select>
          </Show>
        )}
      </Field>
      <Show when={field().secret && field().kept && !props.disabled}>
        <label class="check">
          <input type="checkbox" name={`${field().id}.forget`} />
          <span>{text('forgetKey')}</span>
        </label>
      </Show>
    </div>
  );
}

function Remove(props: { connection: ToolboxConnection; onRemoved: (connection: ToolboxConnection) => void }) {
  const [isAsking, setIsAsking] = createSignal(false);
  const remove = mutation({
    run: () => removeToolConnection({ path: { service: props.connection.service } }),
    onDone: (connection: ToolboxConnection) => {
      setIsAsking(false);
      props.onRemoved(connection);
    },
  });
  return (
    <>
      <button
        type="button"
        onClick={() => {
          remove.reset();
          setIsAsking(true);
        }}
      >
        {text('removeConnection')}
      </button>
      <Dialog
        open={isAsking()}
        onOpenChange={setIsAsking}
        title={text('removeTitle', { service: props.connection.title })}
        description={text('removeHint', { service: props.connection.title })}
        closeLabel={text('close')}
      >
        <ErrorMessage error={remove.error()} />
        <div class={styles.buttons}>
          <button type="button" class="primary" disabled={remove.working()} onClick={() => remove.start()}>
            {text('removeConnection')}
          </button>
          <button type="button" onClick={() => setIsAsking(false)}>
            {text('keepIt')}
          </button>
        </div>
      </Dialog>
    </>
  );
}

/** The answer of a check: whether the service answered, in its words, and the run it made with its cost. */
function CheckAnswer(props: { check: ToolboxConnectionCheck; base: string }) {
  const status = () => {
    if (!props.check.checked) return { status: 'queued', label: text('notChecked') };
    if (props.check.ok) return { status: 'completed', label: text('works') };
    return { status: 'failed', label: text('doesNotWork') };
  };
  return (
    <div class={styles.receipt} role="status">
      <Status status={status().status} label={status().label} />
      <span>{props.check.message}</span>
      <Show when={props.check.run}>
        {(run) => (
          <>
            <span class={styles.figure}>{costOf(run())}</span>
            <Link class="text-link" href={`${props.base}/toolbox/runs/${run().id}`}>
              {text('openRun')}
            </Link>
          </>
        )}
      </Show>
    </div>
  );
}

function Check(props: { connection: ToolboxConnection; base: string }) {
  const cache = useCache();
  const check = mutation({
    run: () => checkToolConnection({ path: { service: props.connection.service } }),
    onDone: () => cache.invalidate(['toolbox', 'runs']),
  });
  return (
    <section class={['panel', styles.stack]} aria-labelledby="check-title">
      <div class={styles.head}>
        <h2 class={styles.heading} id="check-title">
          {text('checkTitle')}
        </h2>
        <p class={styles.muted}>{text('checkNote', { service: props.connection.title })}</p>
      </div>
      <div class={styles.buttons}>
        <button type="button" disabled={check.working()} onClick={() => check.start()}>
          {check.working() ? text('checking') : text('check')}
        </button>
      </div>
      <ErrorMessage error={check.error()} />
      <Show when={check.answer()}>{(answer) => <CheckAnswer check={answer()} base={props.base} />}</Show>
    </section>
  );
}

function ConnectionForm(props: { connection: ToolboxConnection; onSaved: (connection: ToolboxConnection) => void }) {
  let form: HTMLFormElement | undefined;
  const [told, setTold] = createSignal<string>();
  const save = mutation({
    run: (fields: Record<string, string | null>) =>
      setToolConnection({ path: { service: props.connection.service }, body: { fields: asBody(fields) } }),
    onDone: (connection: ToolboxConnection) => {
      form?.reset();
      props.onSaved(connection);
      setTold(text('connectionSaved'));
    },
  });
  createEffect(save.error, (error) => {
    if (error && form) focusFirstProblem(form);
  });
  return (
    <form
      ref={(element) => {
        form = element;
      }}
      class={styles.form}
      autocomplete="off"
      onInput={() => setTold(undefined)}
      onSubmit={(event) => {
        event.preventDefault();
        // Read before the save starts: the fields are disabled while it works, and a disabled field sends nothing.
        save.start(changesOf(props.connection.fields, new FormData(event.currentTarget)));
      }}
    >
      <For each={props.connection.fields} keyed={(field) => `${field.id}:${field.kept}:${field.value ?? ''}`}>
        {(field) => <OneField field={field()} error={save.error()} disabled={save.working()} />}
      </For>
      <ErrorMessage error={save.error()} />
      <div class={styles.buttons}>
        <button type="submit" class="primary" disabled={save.working()}>
          {text('saveConnection')}
        </button>
        <Show when={props.connection.connected}>
          <Remove
            connection={props.connection}
            onRemoved={(connection) => {
              props.onSaved(connection);
              setTold(text('connectionRemoved'));
            }}
          />
        </Show>
        <span role="status">{told()}</span>
      </div>
    </form>
  );
}

/** What is kept, for somebody who may not change it. A key only says that it is there. */
function KeptFields(props: { fields: readonly ToolboxConnectionField[] }) {
  const valueOf = (field: ToolboxConnectionField) => {
    if (field.secret) return field.kept ? text('kept') : text('keyNotKept');
    return field.value || text('notSet');
  };
  return (
    <>
      <dl class="metadata">
        <For each={props.fields} keyed={(field) => field.id}>
          {(field) => (
            <div>
              <dt>{field().label}</dt>
              <dd>{valueOf(field())}</dd>
            </div>
          )}
        </For>
      </dl>
      <p class={styles.muted}>{text('ownersConnect')}</p>
    </>
  );
}

/** One service: what connecting it takes, its fields with each key shown only as kept, and a check that it works. */
export default function Connection(props: SectionProps) {
  const params = useParams<{ service: string }>();
  const cache = useCache();
  const isOwner = createMayChange('owner');
  const connection = query(() => ({
    key: ['toolbox', 'connection', idOf(params.service)],
    read: (signal) => getToolConnection({ path: { service: idOf(params.service) }, signal }),
  }));
  function keep(saved: ToolboxConnection) {
    cache.write(['toolbox', 'connection', saved.service], saved);
    cache.invalidate(['toolbox', 'connections']);
  }
  return (
    <div class={styles.page}>
      <ErrorMessage error={connection.error()} />
      <Show when={connection.data()}>
        {(found) => (
          <>
            <section class={['panel', styles.stack]} aria-labelledby="connection-title">
              <div class={styles.head}>
                <div class={styles.itemHead}>
                  <h2 class={styles.title} id="connection-title">
                    {found().title}
                  </h2>
                  <Status status={connectionState(found()).status} label={connectionState(found()).label} />
                </div>
                <Show when={found().changedAt}>
                  {(changed) => <p class={styles.meta}>{text('savedBy', { time: timeOf(changed()), who: found().changedBy ?? '' })}</p>}
                </Show>
              </div>
              <Show when={isOwner()} fallback={<KeptFields fields={found().fields} />}>
                <ConnectionForm connection={found()} onSaved={keep} />
              </Show>
            </section>
            <Show when={found().connected}>
              <ForEditors>
                <Check connection={found()} base={props.base} />
              </ForEditors>
            </Show>
          </>
        )}
      </Show>
    </div>
  );
}
