// SPDX-License-Identifier: Apache-2.0
import type { ReportToolProps } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { Empty, ErrorMessage, Link, LoadingRows } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { createSavedView, getSavedView, type SavedView, type SavedViewReport, updateSavedView } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createEffect, createSignal, Show, untrack } from 'solid-js';
import styles from './reports.module.css';
import { text } from './texts/texts.ts';
import { addressOf, goneFrom, settingsOf, viewKey, viewsKey } from './views.ts';

const longestName = 120;
const conflict = 409;

type SaveProps = Pick<ReportToolProps, 'project' | 'base' | 'settings'> & { report: SavedViewReport; view?: SavedView };

/** Keeps the settings of the report under a name, in the view it was opened from or in a new one. */
function Save(props: SaveProps) {
  const cache = useCache();
  const [name, setName] = createSignal(untrack(() => props.view?.name ?? ''));
  const [revision, setRevision] = createSignal(untrack(() => props.view?.revision ?? 1));
  // A second click with the same content asks with the same key, so it finds the view of the first one.
  let asked = { content: '', key: '' };
  function keyOf(content: string) {
    if (asked.content !== content) asked = { content, key: crypto.randomUUID() };
    return asked.key;
  }
  const save = mutation({
    run: (asNew: boolean) => {
      const values = { name: name().trim(), report: props.report, filters: { ...props.settings } };
      const { view } = props;
      if (view && !asNew) return updateSavedView({ path: { id: props.project.id, viewId: view.id }, body: { ...values, revision: revision() } });
      return createSavedView({ path: { id: props.project.id }, body: values, requestKey: keyOf(JSON.stringify(values)) });
    },
    onDone: async (saved) => {
      if (saved.id === props.view?.id) setRevision(saved.revision);
      cache.write(viewKey(props.project.id, saved.id), saved);
      await cache.invalidate(viewsKey(props.project.id));
    },
  });
  const isLocked = () => save.working() || !name().trim();
  const isStale = () => {
    const error = save.error();
    return error instanceof ApiError && error.status === conflict;
  };
  return (
    <details class={styles.save}>
      <summary>{props.view ? text('savedView', { name: props.view.name }) : text('saveThis')}</summary>
      <div class={styles.inside}>
        <form
          class={styles.form}
          onSubmit={(event) => {
            event.preventDefault();
            save.start(false);
          }}
        >
          <label>
            {text('name')}
            <input required maxlength={longestName} value={name()} onInput={(event) => setName(event.currentTarget.value)} />
          </label>
          <div class={styles.buttons}>
            <button type="submit" disabled={isLocked()}>
              {props.view ? text('update') : text('save')}
            </button>
            <Show when={props.view}>
              <button type="button" class="text-button" disabled={isLocked()} onClick={() => save.start(true)}>
                {text('saveAsNew')}
              </button>
            </Show>
          </div>
        </form>
        <ErrorMessage error={save.error()} />
        <Show when={isStale() && props.view}>
          {(view) => (
            <a class="text-link" href={addressOf(props.base, view())}>
              {text('reload')}
            </a>
          )}
        </Show>
        <Show when={save.answer()}>
          {(saved) => (
            <p role="status">
              {text('saved', { name: saved().name })}{' '}
              <Link class="text-link" href={addressOf(props.base, saved())}>
                {text('openSaved')}
              </Link>
            </p>
          )}
        </Show>
        <Link class="text-link" href={`${props.base}/saved-views`}>
          {text('manage')}
        </Link>
      </div>
    </details>
  );
}

/** Stands beside the settings of a report: opens the view the address names, and saves what the report shows. */
export default function SaveView(props: ReportToolProps) {
  const id = () => props.view ?? '';
  const view = query(() => ({
    key: viewKey(props.project.id, id()),
    read: (signal) => getSavedView({ path: { id: props.project.id, viewId: id() }, signal }),
    when: id() !== '',
  }));
  const opened = () => {
    const found = view.data();
    return id() && found?.report === props.report ? found : undefined;
  };
  const misplaced = () => {
    const found = view.data();
    return id() && found && found.report !== props.report ? found : undefined;
  };
  // Only the first look of a view fills in the report. What a person changes afterwards stays.
  createEffect(
    () => opened()?.id,
    () => {
      const found = untrack(opened);
      if (found) props.onOpen(settingsOf(found));
    },
  );
  /** An audit of the view is gone, and nobody chose another one yet. */
  const isMissingAudit = () => {
    const found = opened();
    return found !== undefined && goneFrom(found).some((filter) => !props.settings[filter]);
  };
  const report = () => props.report as SavedViewReport;
  return (
    <>
      <Show when={id() && view.loading()}>
        <LoadingRows label={text('opening')} rows={2} />
      </Show>
      <Show when={id() && view.failed()}>
        <ErrorMessage error={view.error()} />
        <Link class="text-link" href={`${props.base}/saved-views`}>
          {text('back')}
        </Link>
      </Show>
      <Show when={misplaced()}>
        {(other) => (
          <Empty title={text('otherReport')} icon="bookmark-check">
            <Link class="button-link" href={addressOf(props.base, other())}>
              {text('openOther')}
            </Link>
          </Empty>
        )}
      </Show>
      <Show when={isMissingAudit()}>
        <p class="notice" role="status">
          {text('auditGone')}
        </p>
      </Show>
      <ForEditors>
        <Show when={id() ? opened()?.id : 'new'} keyed>
          <Save project={props.project} base={props.base} report={report()} settings={props.settings} view={opened()} />
        </Show>
      </ForEditors>
    </>
  );
}
