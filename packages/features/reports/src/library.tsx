// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Link, LoadingRows, NativeSelect, PageState } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { listSavedViews, type SavedView, updateSavedView } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createSignal, For, onSettled, Show, untrack } from 'solid-js';
import styles from './reports.module.css';
import { text } from './texts/texts.ts';
import { addressOf, pageOf, separator, summaryOf, viewKey, viewsKey } from './views.ts';

const pageSize = 10;
const longestName = 120;
const conflict = 409;

type State = 'active' | 'archived';

interface RenameProps {
  view: SavedView;
  working: boolean;
  onSave: (name: string) => void;
  onCancel: () => void;
}

/** Takes the focus, since the button that opened it is gone. */
function Rename(props: RenameProps) {
  let field: HTMLInputElement | undefined;
  const [name, setName] = createSignal(untrack(() => props.view.name));
  onSettled(() => field?.focus());
  return (
    <form
      class={styles.form}
      onSubmit={(event) => {
        event.preventDefault();
        props.onSave(name().trim());
      }}
    >
      <label>
        {text('newName')}
        <input
          ref={(element) => {
            field = element;
          }}
          required
          maxlength={longestName}
          value={name()}
          onInput={(event) => setName(event.currentTarget.value)}
        />
      </label>
      <button type="submit" disabled={props.working || !name().trim()}>
        {text('saveName')}
      </button>
      <button type="button" class="text-button" onClick={() => props.onCancel()}>
        {text('cancel')}
      </button>
    </form>
  );
}

function ViewEntry(props: { view: SavedView; project: string; base: string }) {
  const cache = useCache();
  // The revision the name was opened at: a name typed over an older one must not win over what somebody wrote meanwhile.
  const [renamed, setRenamed] = createSignal<number>();
  const readAgain = () => cache.invalidate(viewsKey(props.project));
  const change = mutation({
    run: (body: { revision: number; name?: string; archived?: boolean }) =>
      updateSavedView({ path: { id: props.project, viewId: props.view.id }, body }),
    onDone: async (saved) => {
      cache.write(viewKey(props.project, saved.id), saved);
      setRenamed(undefined);
      await readAgain();
    },
    onFailed: async (error) => {
      if (!(error instanceof ApiError) || error.status !== conflict) return;
      setRenamed(undefined);
      await readAgain();
    },
  });
  return (
    <article class={styles.view}>
      <div class={styles.label}>
        <h2>{props.view.name}</h2>
        <p class={styles.muted}>{text(`report.${props.view.report}`)}</p>
        <p class={styles.muted}>
          <For each={summaryOf(props.view)}>
            {(part, index) => (
              <>
                {index() > 0 && separator}
                <span class={styles.part}>{part}</span>
              </>
            )}
          </For>
        </p>
        <p class={styles.muted}>{text('changed', { time: displayTime(props.view.updatedAt) })}</p>
      </div>
      <Show
        when={renamed()}
        fallback={
          <div class={styles.buttons}>
            <Link class="button-link" href={addressOf(props.base, props.view)}>
              {text('open')}
            </Link>
            <ForEditors>
              <button type="button" class="text-button" onClick={() => setRenamed(props.view.revision)}>
                {text('rename')}
              </button>
              <button
                type="button"
                class="text-button"
                disabled={change.working()}
                onClick={() => change.start({ revision: props.view.revision, archived: !props.view.archivedAt })}
              >
                {props.view.archivedAt ? text('restore') : text('archive')}
              </button>
            </ForEditors>
          </div>
        }
      >
        {(revision) => (
          <Rename
            view={props.view}
            working={change.working()}
            onSave={(name) => change.start({ revision: revision(), name })}
            onCancel={() => setRenamed(undefined)}
          />
        )}
      </Show>
      <ErrorMessage error={change.error()} />
    </article>
  );
}

/** The saved views of a project: open one, rename it, put it away or bring it back. */
export default function Library(props: SectionProps) {
  const [state, setState] = createSignal<State>('active');
  const [offset, setOffset] = createSignal(0);
  const views = query(() => ({
    key: [...viewsKey(props.project.id), state(), offset()],
    read: (signal) =>
      listSavedViews({ path: { id: props.project.id }, query: { state: state(), limit: pageSize, offset: offset() }, signal }),
  }));
  const isFirst = () => state() === 'active' && offset() === 0;
  const nothing = () => {
    if (offset() > 0) return text('nothingHere');
    return state() === 'active' ? text('noViews') : text('noArchived');
  };
  const choices = [
    { value: 'active', label: text('active') },
    { value: 'archived', label: text('archived') },
  ];
  return (
    <div class={`panel ${styles.library}`}>
      <label class={styles.show} for="views-state">
        {text('show')}
        <NativeSelect
          id="views-state"
          value={state()}
          choices={choices}
          onPick={(next) => {
            setState(next as State);
            setOffset(0);
          }}
        />
      </label>
      <Show when={views.failed()}>
        <ErrorMessage error={views.error()} />
        <div>
          <button type="button" onClick={() => views.readAgain()}>
            {text('retry')}
          </button>
        </div>
      </Show>
      <Show when={views.loading()}>
        <LoadingRows label={text('loading')} rows={4} />
      </Show>
      <Show when={views.data()}>
        {(found) => (
          <>
            <Show
              when={found().items.length > 0}
              fallback={
                <PageState state={isFirst() ? 'nothing_yet' : 'nothing_found'} title={nothing()} icon="bookmark-check">
                  <Show when={isFirst()}>
                    <ForEditors first>
                      <p>
                        {text('hintBefore')}{' '}
                        <Link class="text-link" href={pageOf(props.base, 'answer-cohorts')}>
                          {text('report.answer-cohorts')}
                        </Link>{' '}
                        {text('hintBetween')}{' '}
                        <Link class="text-link" href={pageOf(props.base, 'audit-history')}>
                          {text('report.audit-history')}
                        </Link>
                        {text('hintAfter')}
                      </p>
                    </ForEditors>
                  </Show>
                </PageState>
              }
            >
              <div>
                <For each={found().items} keyed={(view) => view.id}>
                  {(view) => <ViewEntry view={view()} project={props.project.id} base={props.base} />}
                </For>
              </div>
            </Show>
            <Show when={offset() > 0 || found().hasMore}>
              <nav class={styles.pager} aria-label={text('pages')}>
                <button type="button" disabled={offset() === 0} onClick={() => setOffset(offset() - pageSize)}>
                  {text('previous')}
                </button>
                <span>{text('page', { page: offset() / pageSize + 1 })}</span>
                <button type="button" disabled={!found().hasMore} onClick={() => setOffset(offset() + pageSize)}>
                  {text('next')}
                </button>
              </nav>
            </Show>
          </>
        )}
      </Show>
    </div>
  );
}
