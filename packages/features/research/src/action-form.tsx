// SPDX-License-Identifier: Apache-2.0
import { sharedKeys } from '@ever-pinler/contract-feature';
import { ErrorMessage, Field, Link, NativeSelect } from '@ever-pinler/kit-ui';
import { readAll } from '@ever-pinler/runtime-api-client';
import { type Action, type ActionPatch, getRun, listRuns, updateAction } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createSignal, Show } from 'solid-js';
import { isPriority, isStatus, priorityChoices, statusChoices } from './decisions.ts';
import { actionsKey } from './keys.ts';
import styles from './research.module.css';
import { text } from './texts/texts.ts';

/** What a person typed, or nothing for an empty field. */
const written = (value: string) => value.trim() || null;

/** The later completed runs of the same measurement, which are the only ones that can show an action is done. */
function VerificationRun(props: { item: Action; base: string; value: string; onPick: (run: string) => void }) {
  const project = () => props.item.projectId;
  const advised = query(() => ({
    key: [sharedKeys.run, project(), props.item.runId],
    read: (signal) => getRun({ path: { id: project(), runId: props.item.runId }, signal }),
  }));
  const series = () => advised.data()?.series ?? '';
  const later = query(() => ({
    key: ['research', 'series', project(), series()],
    read: (signal) => readAll((page) => listRuns({ path: { id: project() }, query: { ...page, series: series(), status: 'completed' }, signal })),
    when: series() !== '',
  }));
  const choices = () => {
    const after = advised.data()?.createdAt ?? '';
    const runs = later.data()?.filter((run) => run.id !== props.item.runId && run.createdAt > after) ?? [];
    return runs.map((run) => ({ value: run.id, label: `${displayTime(run.createdAt)} · ${run.id.slice(0, 8)}` }));
  };
  return (
    <>
      <ErrorMessage error={advised.error() ?? later.error()} />
      <Show
        when={!later.succeeded() || choices().length > 0}
        fallback={
          <p class={styles.muted}>
            {text('noLaterRun')}{' '}
            <Link class="text-link" href={`${props.base}/research?run=${props.item.runId}`}>
              {text('runAgain')}
            </Link>
          </p>
        }
      >
        <Field label={text('verificationRun')}>
          {(control) => (
            <NativeSelect
              id={control.id}
              value={props.value}
              choices={[{ value: '', label: text('selectVerification') }, ...choices()]}
              disabled={!later.succeeded()}
              required
              onPick={props.onPick}
            />
          )}
        </Field>
      </Show>
    </>
  );
}

/** Records what a person decided about an action: how urgent it is, where it stands, who does it and where. */
export function ActionForm(props: { item: Action; base: string; onSaved: () => void }) {
  const cache = useCache();
  const { id, projectId, priority: urgency, status: state, owner: name, externalRef, verificationRunId } = props.item;
  const [priority, setPriority] = createSignal<Action['priority']>(urgency);
  const [status, setStatus] = createSignal<Action['status']>(state);
  const [owner, setOwner] = createSignal(name ?? '');
  const [reference, setReference] = createSignal(externalRef ?? '');
  const [proof, setProof] = createSignal(verificationRunId ?? '');
  const isVerified = () => status() === 'verified';
  const save = mutation({
    run: (body: ActionPatch) => updateAction({ path: { id: projectId, actionId: id }, body }),
    onDone: async () => {
      await cache.invalidate(actionsKey(projectId));
      props.onSaved();
    },
  });
  const submit = (event: SubmitEvent) => {
    event.preventDefault();
    save.start({
      priority: priority(),
      status: status(),
      owner: written(owner()),
      externalRef: written(reference()),
      verificationRunId: isVerified() ? written(proof()) : null,
    });
  };
  return (
    <form class={styles.decision} onSubmit={submit}>
      <div class={styles.fields}>
        <Field label={text('priority')}>
          {(control) => (
            <NativeSelect id={control.id} value={priority()} choices={priorityChoices()} onPick={(picked) => isPriority(picked) && setPriority(picked)} />
          )}
        </Field>
        <Field label={text('status')}>
          {(control) => (
            <NativeSelect id={control.id} value={status()} choices={statusChoices()} onPick={(picked) => isStatus(picked) && setStatus(picked)} />
          )}
        </Field>
        <Field label={text('owner')} note={text('optional')}>
          {(control) => (
            <input id={control.id} type="text" maxlength="160" aria-describedby={control.describedBy} value={owner()} onInput={(event) => setOwner(event.currentTarget.value)} />
          )}
        </Field>
        <Field label={text('workReference')} note={text('optional')}>
          {(control) => (
            <input
              id={control.id}
              type="text"
              maxlength="1024"
              aria-describedby={control.describedBy}
              value={reference()}
              onInput={(event) => setReference(event.currentTarget.value)}
            />
          )}
        </Field>
        <Show when={isVerified()}>
          <VerificationRun item={props.item} base={props.base} value={proof()} onPick={setProof} />
        </Show>
      </div>
      <ErrorMessage error={save.error()} />
      <button type="submit" disabled={save.working() || (isVerified() && proof() === '')}>
        {save.working() ? text('saving') : text('saveAction')}
      </button>
    </form>
  );
}
