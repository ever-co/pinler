// SPDX-License-Identifier: Apache-2.0
// The press releases of a project: start one for an announcement, write it, let Pinler check it, approve its exact text
// and copy it out. Pinler sends nothing.
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { Empty, ErrorMessage, Icon, LoadingRows, Status } from '@ever-pinler/kit-ui';
import { createPressRelease, listPressReleases, type PressRelease, type PressReleaseList } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createSignal, For, Show } from 'solid-js';
import { pressKey, ReleaseEditor } from './press-editor.tsx';
import { Journalists } from './press-journalists.tsx';
import {
  kindOf,
  pageRange,
  pressKindLabel,
  pressKinds,
  pressName,
  pressPageSize,
  type PressState,
  pressStateLabel,
  pressStates,
  stateOf,
} from './press-labels.ts';
import styles from './press.module.css';
import submissions from './submissions.module.css';
import { text } from './texts/texts.ts';

type OnChanged = (release: PressRelease) => unknown;

const stateColours: Record<PressState, string> = { draft: 'queued', approved: 'ready', archived: 'archived' };

function NewRelease(props: { project: string; onCreated: OnChanged }) {
  const create = mutation({
    run: (kind: string) => createPressRelease({ path: { id: props.project }, body: { kind: kindOf(kind) } }),
    onDone: (release) => props.onCreated(release),
  });
  return (
    <div class={styles.new}>
      <form
        class={styles.inline}
        onSubmit={(event) => {
          event.preventDefault();
          create.start(String(new FormData(event.currentTarget).get('kind')));
        }}
      >
        <label>
          {text('whatDoYouAnnounce')}
          <select name="kind">
            <For each={pressKinds}>
              {(kind) => (
                <option value={kind} selected={kind === 'launch'}>
                  {pressKindLabel(kind)}
                </option>
              )}
            </For>
          </select>
        </label>
        <button type="submit" class="primary" disabled={create.working()}>
          {create.working() ? text('starting') : text('startRelease')}
        </button>
      </form>
      <ErrorMessage error={create.error()} />
    </div>
  );
}

function ReleaseRow(props: { project: string; release: PressRelease; open: boolean; onToggle: () => void; onChanged: OnChanged }) {
  const name = () => pressName(props.release);
  const toggleLabel = () => text(props.open ? 'closeRelease' : 'openRelease', { name: name() });
  return (
    <li class={`plan-item ${submissions.opening}`}>
      <div class={submissions.item}>
        <span class={submissions.mark} aria-hidden="true">
          <Icon name="megaphone" />
        </span>
        <div class={submissions.itemBody}>
          <h3>{name()}</h3>
          <p class={submissions.line}>
            <Status status={stateColours[props.release.state]} label={pressStateLabel(props.release.state)} />
            <span>{text('releaseLine', { kind: pressKindLabel(props.release.kind), time: displayTime(props.release.updatedAt) })}</span>
          </p>
        </div>
        <div class={submissions.itemControls}>
          <button
            type="button"
            class="text-button"
            aria-expanded={props.open ? 'true' : 'false'}
            aria-label={toggleLabel()}
            onClick={() => props.onToggle()}
          >
            {props.open ? text('close') : text('open')}
          </button>
        </div>
      </div>
      <Show when={props.open}>
        <div class={submissions.itemMore}>
          <ReleaseEditor project={props.project} releaseId={props.release.id} onChanged={props.onChanged} />
        </div>
      </Show>
    </li>
  );
}

function StateChoice(props: { list: PressReleaseList; state: PressState; onChoose: (state: PressState) => void }) {
  return (
    <div class={`form-row ${styles.filters}`}>
      <label>
        {text('show')}
        <select value={props.state} onChange={(event) => props.onChoose(stateOf(event.currentTarget.value))}>
          <For each={pressStates}>
            {(state) => <option value={state}>{text('stateCount', { state: pressStateLabel(state), count: props.list.counts[state] })}</option>}
          </For>
        </select>
      </label>
    </div>
  );
}

export default function PressReleases(props: SectionProps) {
  const cache = useCache();
  const project = () => props.project.id;
  const [state, setState] = createSignal<PressState>('draft');
  const [offset, setOffset] = createSignal(0);
  const [openId, setOpenId] = createSignal<string | null>(null);
  const [moved, setMoved] = createSignal<string | null>(null);
  const list = query(() => ({
    key: [...pressKey(project()), 'list', state(), offset()],
    read: (signal) =>
      listPressReleases({ path: { id: project() }, query: { state: state(), limit: pressPageSize, offset: offset() }, signal }),
    // The page before stays in view while the next one loads.
    keepPrevious: true,
  }));
  function show(next: PressState) {
    setState(next);
    setOffset(0);
  }
  // A release stays in view under its new state; an archived one leaves the list with a line.
  function follow(release: PressRelease) {
    setMoved(null);
    if (release.state === 'archived') {
      setOpenId(null);
      setMoved(text('movedToArchive', { name: pressName(release) }));
    } else {
      setOpenId(release.id);
      if (release.state !== state()) show(release.state);
    }
    return cache.invalidate([...pressKey(project()), 'list']);
  }
  function toggle(id: string) {
    setMoved(null);
    setOpenId(openId() === id ? null : id);
  }
  const shown = () => list.data()?.releases.length ?? 0;
  const known = () => {
    const data = list.data();
    return Boolean(data) && pressStates.some((one) => (data?.counts[one] ?? 0) > 0);
  };
  const hasMore = () => {
    const data = list.data();
    return Boolean(data) && (data?.offset ?? 0) + shown() < (data?.total ?? 0);
  };
  return (
    <div class={submissions.page}>
      <section class="panel" aria-labelledby="press-title">
        <div class="panel-title">
          <h2 id="press-title">{text('press')}</h2>
          <Show when={list.data() && shown() > 0}>
            <span class="counter">{pageRange(list.data() ?? { offset: 0, total: 0 }, shown())}</span>
          </Show>
        </div>
        <p class={styles.intro}>{text('pressIntro')}</p>
        <ForEditors>
          <NewRelease project={project()} onCreated={follow} />
        </ForEditors>
        <Show when={known() && list.data()}>
          {(data) => (
            <StateChoice
              list={data()}
              state={state()}
              onChoose={(next) => {
                show(next);
                setOpenId(null);
                setMoved(null);
              }}
            />
          )}
        </Show>
        <Show when={moved()}>
          {(line) => (
            <p class="notice" role="status">
              {line()}
            </p>
          )}
        </Show>
        <ErrorMessage error={list.error()} />
        <Show when={list.loading()}>
          <LoadingRows label={text('loadingPress')} rows={3} />
        </Show>
        <Show when={list.data() && !known()}>
          <Empty title={text('noPress')} icon="megaphone">
            <ForEditors first>
              <p>{text('noPressNote')}</p>
            </ForEditors>
          </Empty>
        </Show>
        <Show when={known() && shown() === 0}>
          <p class="muted">{text('noneInState', { state: pressStateLabel(state()).toLowerCase() })}</p>
        </Show>
        <Show when={shown() > 0}>
          <ul class={styles.releases}>
            {/* Keyed by id, so a release read again keeps its row and an open editor. */}
            <For each={list.data()?.releases ?? []} keyed={(release) => release.id}>
              {(release) => (
                <ReleaseRow
                  project={project()}
                  release={release()}
                  open={openId() === release().id}
                  onToggle={() => toggle(release().id)}
                  onChanged={follow}
                />
              )}
            </For>
          </ul>
        </Show>
        <Show when={offset() > 0 || hasMore()}>
          <div class="pager">
            <button type="button" class="quiet" disabled={offset() === 0} onClick={() => setOffset(Math.max(0, offset() - pressPageSize))}>
              {text('previous')}
            </button>
            <button type="button" class="quiet" disabled={!hasMore()} onClick={() => setOffset(offset() + pressPageSize)}>
              {text('next')}
            </button>
          </div>
        </Show>
      </section>
      <ForEditors>
        <Journalists project={project()} />
      </ForEditors>
    </div>
  );
}
