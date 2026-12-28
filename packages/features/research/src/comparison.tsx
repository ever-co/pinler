// SPDX-License-Identifier: Apache-2.0
import { type Column, DataTable } from '@ever-pinler/kit-table';
import { ErrorMessage, NativeSelect, Source } from '@ever-pinler/kit-ui';
import { readAll } from '@ever-pinler/runtime-api-client';
import { compareRuns, listRuns, type Observation, type Run } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createSignal, Show } from 'solid-js';
import { type ChangedFinding, changesOf } from './changes.ts';
import { figureOf, kindName, labelOf } from './names.ts';
import styles from './research.module.css';
import { text } from './texts/texts.ts';

/** The values of one side. A finding the run does not hold was not observed, which is not the same as no value. */
function sideOf(values: readonly Observation['value'][]): string {
  if (values.length === 0) return text('unobserved');
  return values.map((value) => figureOf({ value })).join(', ');
}

const columnsOf = (): Column<ChangedFinding>[] => [
  {
    id: 'finding',
    label: text('changedObservation'),
    value: ({ observation }) => labelOf(observation),
    always: true,
    cell: ({ observation }) => (
      <span class={styles.changed}>
        {labelOf(observation)}
        <small>
          {kindName(observation)} <Source raw={observation.url} />
        </small>
      </span>
    ),
  },
  { id: 'baseline', label: text('baseline'), value: ({ before }) => sideOf(before) },
  { id: 'current', label: text('current'), value: ({ after }) => sideOf(after) },
];

/** What changed since an earlier run that asked the same: pick the run, then read what differs. */
export function Comparison(props: { run: Run }) {
  const [open, setOpen] = createSignal(false);
  const [baseline, setBaseline] = createSignal('');
  const path = () => ({ id: props.run.projectId });
  const earlier = query(() => ({
    key: ['research', 'series', props.run.projectId, props.run.series],
    read: (signal) => readAll((page) => listRuns({ path: path(), query: { ...page, series: props.run.series, status: 'completed' }, signal })),
    when: open(),
  }));
  const candidates = () => earlier.data()?.filter(({ id, createdAt }) => id !== props.run.id && createdAt <= props.run.createdAt) ?? [];
  const pair = query(() => ({
    key: ['research', 'comparison', props.run.projectId, props.run.id, baseline()],
    read: (signal) => compareRuns({ path: { ...path(), runId: props.run.id, baselineId: baseline() }, signal }),
    when: baseline() !== '',
  }));
  const columns = columnsOf();
  const changes = () => {
    const found = pair.data();
    return found && changesOf(found.baseline.observations, found.current.observations);
  };
  return (
    <details onToggle={(event) => setOpen(event.currentTarget.open)}>
      <summary>{text('compare')}</summary>
      <section class={`panel ${styles.comparison}`} aria-labelledby="comparison-title">
        <h2 id="comparison-title">{text('baselineComparison')}</h2>
        <ErrorMessage error={earlier.error() ?? pair.error()} />
        <Show when={earlier.loading()}>
          <p role="status">{text('findingRuns')}</p>
        </Show>
        <Show when={earlier.succeeded()}>
          <Show when={candidates().length > 0} fallback={<p class={styles.muted}>{text('noEarlierRun')}</p>}>
            <label class={styles.filter}>
              {text('baseline')}
              <NativeSelect
                value={baseline()}
                choices={[{ value: '', label: text('selectRun') }, ...candidates().map((run) => ({ value: run.id, label: displayTime(run.createdAt) }))]}
                onPick={setBaseline}
              />
            </label>
          </Show>
        </Show>
        <Show when={pair.loading()}>
          <p role="status">{text('comparing')}</p>
        </Show>
        <Show when={changes()}>
          {(found) => (
            <Show when={found().length > 0} fallback={<p class={styles.muted}>{text('sameValues')}</p>}>
              <DataTable
                label={text('baselineComparison')}
                fileName={`research-comparison-${props.run.id}`}
                rows={found()}
                columns={columns}
                rowId={({ key }) => key}
              />
            </Show>
          )}
        </Show>
      </section>
    </details>
  );
}
