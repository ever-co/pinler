// SPDX-License-Identifier: Apache-2.0
// The pages and sites worth asking for a mention: finding them costs nothing, a person decides about each.
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { Empty, ErrorMessage, Field, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import { listProspects, type ProspectList, type ProspectReasonKind, refreshProspects } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { ImportForm } from './import-form.tsx';
import { keys } from './keys.ts';
import { pageRange, pageSize } from './lines.ts';
import styles from './mentions.module.css';
import { Notice, Pager } from './parts.tsx';
import { ProspectRow } from './prospect-row.tsx';
import { prospectStates, type ProspectState, reasonKinds, reasonLabel, reasonOf, refreshLine, stateLabel, stateOf } from './prospects.ts';
import { Targeting } from './targeting.tsx';
import { text } from './texts/texts.ts';

interface FiltersProps {
  state: ProspectState;
  reason: ProspectReasonKind | undefined;
  counts: ProspectList['counts'];
  onState: (state: ProspectState) => void;
  onReason: (reason: ProspectReasonKind | undefined) => void;
}

function Filters(props: FiltersProps) {
  const states = () =>
    prospectStates.map((state) => ({ value: state, label: text('stateCount', { state: stateLabel(state), count: props.counts[state] }) }));
  const reasons = () => [{ value: '', label: text('anyReason') }, ...reasonKinds.map((kind) => ({ value: kind, label: reasonLabel(kind) }))];
  return (
    <div class={styles.filters}>
      <Field label={text('show')}>
        {(control) => (
          <NativeSelect id={control.id} value={props.state} choices={states()} onPick={(value) => props.onState(stateOf(value))} />
        )}
      </Field>
      <Field label={text('foundBecause')}>
        {(control) => (
          <NativeSelect id={control.id} value={props.reason ?? ''} choices={reasons()} onPick={(value) => props.onReason(reasonOf(value))} />
        )}
      </Field>
    </div>
  );
}

/** Whether the project has any prospect, whatever the filter. */
const hasAny = ({ counts }: ProspectList) => counts.open + counts.shortlisted + counts.skipped > 0;

export function Prospects(props: { project: string; base: string }) {
  const cache = useCache();
  const [state, setState] = createSignal<ProspectState>('open');
  const [reason, setReason] = createSignal<ProspectReasonKind>();
  const [offset, setOffset] = createSignal(0);
  const [moved, setMoved] = createSignal<string>();
  const list = query(() => {
    const kind = reason();
    const filter = kind ? { reason: kind } : {};
    return {
      key: keys.prospects(props.project, state(), kind ?? '', offset()),
      read: (signal) => listProspects({ path: { id: props.project }, query: { state: state(), ...filter, limit: pageSize, offset: offset() }, signal }),
      // The filters and the buttons below the list stay while the next page loads. Its rows do not: they belong to the
      // filter before.
      keepPrevious: true,
    };
  });
  const refresh = mutation({
    run: () => refreshProspects({ path: { id: props.project } }),
    onStart: () => setMoved(undefined),
    onDone: () => {
      // A search can skip open prospects, and with them their pitches.
      void cache.invalidate(keys.pitches(props.project));
      return cache.invalidate(keys.prospects(props.project));
    },
  });
  const known = () => {
    const data = list.data();
    return data && hasAny(data) ? data : undefined;
  };
  const current = () => (list.previous() ? undefined : list.data());
  const shown = () => current()?.prospects.length ?? 0;
  const refreshed = () => {
    const answer = refresh.answer();
    return answer ? refreshLine(answer) : undefined;
  };
  function filter(change: () => void) {
    change();
    setOffset(0);
    setMoved(undefined);
  }
  function sayMoved(line: string) {
    setMoved(line);
    refresh.reset();
  }
  return (
    <section class="panel" aria-labelledby="prospects-title">
      <div class="panel-title">
        <h2 id="prospects-title">{text('prospectsTitle')}</h2>
        <Show when={shown() > 0 && current()}>{(data) => <span class="counter">{pageRange(data(), shown())}</span>}</Show>
      </div>
      <p class={styles.intro}>{text('prospectsIntro')}</p>
      <ForEditors>
        <div class={styles.actions}>
          <button type="button" disabled={refresh.working()} onClick={() => refresh.start()}>
            {refresh.working() ? text('looking') : text('findProspects')}
          </button>
        </div>
      </ForEditors>
      <Notice words={refreshed()} />
      <ErrorMessage error={refresh.error()} />
      <Show when={known()}>
        {(data) => (
          <Filters
            state={state()}
            reason={reason()}
            counts={data().counts}
            onState={(next) => filter(() => setState(next))}
            onReason={(next) => filter(() => setReason(next))}
          />
        )}
      </Show>
      <Notice words={moved()} />
      <ErrorMessage error={list.error()} />
      <Show when={list.loading() || list.previous()}>
        <LoadingRows label={text('loadingProspects')} rows={4} />
      </Show>
      <Show when={list.data() && !known()}>
        <Empty title={text('noProspects')} icon="users">
          <ForEditors first>
            <p>{text('noProspectsNote')}</p>
          </ForEditors>
        </Empty>
      </Show>
      <Show when={known() && current() && shown() === 0}>
        <p class="muted">{text('noneMatch', { state: stateLabel(state()).toLowerCase() })}</p>
      </Show>
      <Show when={shown() > 0}>
        <ul class={styles.entries}>
          <For each={current()?.prospects ?? []} keyed={(prospect) => prospect.id}>
            {(prospect) => <ProspectRow project={props.project} base={props.base} prospect={prospect()} onMoved={sayMoved} />}
          </For>
        </ul>
      </Show>
      <Pager
        label={text('pagerOfProspects')}
        list={list.data()}
        shown={list.data()?.prospects.length ?? 0}
        offset={offset()}
        waiting={list.previous()}
        onOffset={setOffset}
      />
      <ForEditors>
        <details class={styles.more}>
          <summary>{text('importTitle')}</summary>
          <ImportForm project={props.project} />
        </details>
        <details class={styles.more}>
          <summary>{text('targetingTitle')}</summary>
          <Targeting project={props.project} />
        </details>
      </ForEditors>
    </section>
  );
}
