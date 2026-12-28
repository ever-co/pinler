// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, Field, Link, LoadingRows, NativeSelect, Status } from '@ever-pinler/kit-ui';
import { addVisibilityImport, type ImportView, listVisibilityImports, removeVisibilityImport, type SourceView } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { dayOf } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const moment = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' });

/** An import waits for its first read until the source was read to its end once or failed. */
const waiting = (row: ImportView) => !row.readAt && !row.failure;

/** Where the import of one source stands: its state, and when. */
function ImportState(props: { row: ImportView }) {
  const time = (at: string) => moment.format(new Date(at));
  return (
    <Show
      when={props.row.failure}
      fallback={
        <Show when={props.row.readAt} fallback={<Status status="queued" label={text('importWaiting')} />}>
          {(at) => (
            <>
              <Status status="ready" label={text('importRead')} />
              <span class={styles.routeDetail}>{text('importReadAt', { time: time(at()) })}</span>
            </>
          )}
        </Show>
      }
    >
      {(code) => (
        <>
          <Status status="failed" label={text('importFailed')} />
          <span class={styles.routeDetail}>{text('importFailedAt', { code: code(), time: time(props.row.failedAt ?? props.row.createdAt) })}</span>
        </>
      )}
    </Show>
  );
}

function ImportRow(props: { project: string; row: ImportView; title: string }) {
  const cache = useCache();
  const remove = mutation({
    run: () => removeVisibilityImport({ path: { id: props.project, importId: props.row.id } }),
    onSettled: () => cache.invalidate(['visibility', 'imports', props.project]),
  });
  return (
    <tr>
      <th scope="row">{props.title}</th>
      <td data-label={text('sourceProject')}>{props.row.sourceProject}</td>
      <td class={styles.amount} data-label={text('importedAnswers')}>{text('answerCount', { count: props.row.imported, number: numbers.format(props.row.imported) })}</td>
      <td class={styles.searches} data-label={text('status')}>
        <ImportState row={props.row} />
        <ErrorMessage error={remove.error()} />
      </td>
      <td class={styles.amount}>
        <button
          type="button"
          class="quiet"
          disabled={remove.working()}
          aria-label={text('stopImportOf', { source: props.title, project: props.row.sourceProject })}
          onClick={() => remove.start()}
        >
          {text('stopImport')}
        </button>
      </td>
    </tr>
  );
}

/** The form that starts an import: the source, and the project as that source names it. */
function AddImport(props: { project: string; sources: readonly SourceView[] }) {
  const cache = useCache();
  const [plugin, setPlugin] = createSignal('');
  const [sourceProject, setSourceProject] = createSignal('');
  const chosen = () => plugin() || props.sources[0]?.plugin || '';
  const add = mutation({
    run: () => addVisibilityImport({ path: { id: props.project }, body: { plugin: chosen(), sourceProject: sourceProject().trim() } }),
    onDone: () => {
      setSourceProject('');
      void cache.invalidate(['visibility', 'imports', props.project]);
    },
  });
  return (
    <form
      class={styles.importForm}
      onSubmit={(event) => {
        event.preventDefault();
        add.start();
      }}
    >
      <Field label={text('source')}>
        {(control) => (
          <NativeSelect
            id={control.id}
            describedBy={control.describedBy}
            value={chosen()}
            choices={props.sources.map((source) => ({ value: source.plugin, label: source.title }))}
            onPick={setPlugin}
          />
        )}
      </Field>
      <Field label={text('sourceProject')} help={text('sourceProjectHelp')}>
        {(control) => (
          <input id={control.id} aria-describedby={control.describedBy} value={sourceProject()} autocomplete="off" onInput={(event) => setSourceProject(event.currentTarget.value)} />
        )}
      </Field>
      <div class="actions">
        <button type="submit" class="quiet" disabled={sourceProject().trim() === '' || add.working()}>
          {add.working() ? text('startingImport') : text('startImport')}
        </button>
      </div>
      <ErrorMessage error={add.error()} />
    </form>
  );
}

/** The answers a project imports from sources that kept them before: the list, a form to add one, and a button to stop
 * one. An import is read at once and then every hour; the answers it brought stay when it stops. */
export function Imports(props: { project: string }) {
  const imports = query(() => ({
    key: ['visibility', 'imports', props.project],
    read: (signal) => listVisibilityImports({ path: { id: props.project }, signal }),
    poll: (data) => (data?.imports.some(waiting) ? 3000 : false),
  }));
  const titleOf = (plugin: string) => imports.data()?.sources.find((source) => source.plugin === plugin)?.title ?? plugin;
  return (
    <section class="panel" aria-labelledby="visibility-imports">
      <h2 id="visibility-imports" class={styles.heading}>
        {text('imports')}
      </h2>
      <p class={styles.hint}>{text('importsNote')}</p>
      <ErrorMessage error={imports.error()} />
      <Show when={imports.data()} fallback={<LoadingRows label={text('importsLoading')} rows={2} />}>
        {(found) => (
          <div class={styles.judge}>
            <Show when={found().leftOutThrough}>{(through) => <p class={styles.muted}>{text('importsLeaveOut', { through: dayOf(through()) })}</p>}</Show>
            <Show when={found().imports.length > 0} fallback={<p class={styles.muted}>{text('noImports')}</p>}>
              <div class={styles.tableBox}>
                <table class={[styles.slots, styles.imports, styles.stacks]}>
                  <caption class={styles.offscreen}>{text('importList')}</caption>
                  <thead>
                    <tr>
                      <th scope="col">{text('source')}</th>
                      <th scope="col">{text('sourceProject')}</th>
                      <th scope="col" class={styles.amount}>{text('importedAnswers')}</th>
                      <th scope="col" class={styles.searches}>{text('status')}</th>
                      <th scope="col" class={styles.amount}>
                        <span class={styles.offscreen}>{text('importActions')}</span>
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    <For each={found().imports}>{(row) => <ImportRow project={props.project} row={row} title={titleOf(row.plugin)} />}</For>
                  </tbody>
                </table>
              </div>
              <p class={styles.hint}>{text('answersStay')}</p>
            </Show>
            <Show
              when={found().sources.length > 0}
              fallback={
                <p class={styles.muted}>
                  {text('noSources')}{' '}
                  <Link class="text-link" href="/settings/plugins">
                    {text('switchSourceOn')}
                  </Link>
                </p>
              }
            >
              <AddImport project={props.project} sources={found().sources} />
            </Show>
          </div>
        )}
      </Show>
    </section>
  );
}
