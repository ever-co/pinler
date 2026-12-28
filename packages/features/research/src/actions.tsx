// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { Empty, ErrorMessage, Link, LoadingRows, NativeSelect, Source } from '@ever-pinler/kit-ui';
import { readAll } from '@ever-pinler/runtime-api-client';
import { type Action, listActions } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { ActionForm } from './action-form.tsx';
import { isStatus, statusChoices } from './decisions.ts';
import { findingId } from './findings.ts';
import { keepFocus } from './focus.ts';
import { actionsKey } from './keys.ts';
import styles from './research.module.css';
import { text } from './texts/texts.ts';

/** The numbered findings an action stands on, each once and each a link to it in the run that advised the action. */
function Findings(props: { item: Action; base: string }) {
  const places = () => [...new Set(props.item.evidence)];
  return (
    <p class={styles.marks}>
      <span>{text('evidenceList')}</span>
      <For each={places()}>
        {(place) => (
          <Link href={`${props.base}/runs/${props.item.runId}#${findingId(place + 1)}`} aria-label={text('evidence', { number: place + 1 })}>
            {place + 1}
          </Link>
        )}
      </For>
    </p>
  );
}

function Facts(props: { item: Action; base: string }) {
  return (
    <ul class={styles.facts}>
      <li class={styles.priority} data-high={props.item.priority === 'high' ? '' : undefined}>
        {text(`priority.${props.item.priority}`)}
      </li>
      <li>{text(`action.${props.item.status}`)}</li>
      <Show when={props.item.owner}>{(owner) => <li>{text('ownedBy', { name: owner() })}</li>}</Show>
      <Show when={props.item.externalRef}>
        {(reference) => (
          <li>
            {text('workAt', { reference: reference() })} <Source raw={reference()} />
          </li>
        )}
      </Show>
      <Show when={props.item.verificationRunId}>
        {(run) => (
          <li>
            <Link class="text-link" href={`${props.base}/runs/${run()}`}>
              {text('verificationRun')}
            </Link>
          </li>
        )}
      </Show>
    </ul>
  );
}

function ActionEntry(props: { item: Action; base: string }) {
  const [editing, setEditing] = createSignal(false);
  const openerId = () => `action-${props.item.id}-update`;
  function close() {
    setEditing(false);
    keepFocus(openerId(), 'actions-title');
  }
  return (
    <li class={`${styles.watch} ${styles.action}`}>
      <div class={styles.advised}>
        <h3>{props.item.title}</h3>
        <p>{props.item.reason}</p>
        <Facts item={props.item} base={props.base} />
        <Show when={props.item.evidence.length > 0}>
          <Findings item={props.item} base={props.base} />
        </Show>
      </div>
      <ForEditors>
        <button
          type="button"
          id={openerId()}
          class="text-button"
          aria-expanded={editing() ? 'true' : 'false'}
          aria-label={text(editing() ? 'cancelUpdateOf' : 'updateOf', { title: props.item.title })}
          onClick={() => setEditing(!editing())}
        >
          {editing() ? text('cancel') : text('updateAction')}
        </button>
        <Show when={editing()}>
          <ActionForm item={props.item} base={props.base} onSaved={close} />
        </Show>
      </ForEditors>
    </li>
  );
}

/** What the research of a project advised to do, the most urgent first, and what people decided about each. */
export default function Actions(props: SectionProps) {
  const [status, setStatus] = createSignal('');
  const actions = query(() => ({
    key: actionsKey(props.project.id),
    read: (signal) => readAll((page) => listActions({ path: { id: props.project.id }, query: page, signal })),
  }));
  const shown = () => {
    const wanted = status();
    return isStatus(wanted) ? actions.data()?.filter((item) => item.status === wanted) : actions.data();
  };
  const isEmpty = () => actions.succeeded() && shown()?.length === 0;
  return (
    <section class={`panel ${styles.screen}`} aria-labelledby="actions-title">
      <div class={styles.panelTitle}>
        <h2 id="actions-title" tabindex="-1">{text('recommendedActions')}</h2>
        <Show when={(actions.data()?.length ?? 0) > 0}>
          <label class={styles.filter}>
            {text('status')}
            <NativeSelect value={status()} choices={[{ value: '', label: text('allStatuses') }, ...statusChoices()]} onPick={setStatus} />
          </label>
        </Show>
      </div>
      <ErrorMessage error={actions.error()} />
      <Show when={actions.loading()}>
        <LoadingRows label={text('loadingActions')} rows={4} />
      </Show>
      <Show when={isEmpty()}>
        <Empty title={status() ? text('noActionsWithStatus') : text('noActions')} icon="clipboard-list">
          <Show when={!status()}>
            <p>{text('noActionsHint')}</p>
          </Show>
        </Empty>
      </Show>
      <Show when={(shown()?.length ?? 0) > 0}>
        <ol class={styles.list}>
          <For each={shown() ?? []}>{(item) => <ActionEntry item={item} base={props.base} />}</For>
        </ol>
      </Show>
    </section>
  );
}
