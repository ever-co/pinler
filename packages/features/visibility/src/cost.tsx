// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { type Column, DataTable } from '@ever-pinler/kit-table';
import { ErrorMessage, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import { type CallsView, getVisibilitySpend, listVisibilityEngines, type SpendRowView } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { createEffect, createMemo, createSignal, For, Show } from 'solid-js';
import { Notices } from './notices.tsx';
import { price } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const monthName = new Intl.DateTimeFormat('en', { month: 'long', year: 'numeric', timeZone: 'UTC' });
/** How many months back a person may look. */
const monthsBack = 12;
const callKinds = ['setup', 'suggest', 'translate', 'opportunities', 'judge', 'label'] as const;

/** A month as the server writes it, `2026-03`. */
function written(year: number, month: number) {
  return `${year}-${String(month + 1).padStart(2, '0')}`;
}

/** The month the server counts as this one, `2026-03`, and the ones before it, the latest first. */
function lastMonths(current: string) {
  const [year = 0, month = 1] = current.split('-').map(Number);
  return Array.from({ length: monthsBack }, (_, back) => {
    const first = new Date(Date.UTC(year, month - 1 - back, 1));
    return { value: written(first.getUTCFullYear(), first.getUTCMonth()), label: monthName.format(first) };
  });
}

function kindName(kind: string) {
  const known = callKinds.find((one) => one === kind);
  return known ? text(`call.${known}`) : kind;
}

/** What the suppliers reported for a pair, and for how many of its samples when not for all. */
function reportedOf(row: SpendRowView) {
  if (row.reportedSamples === 0) return undefined;
  if (row.reportedSamples === row.samples) return price(row.reportedMicros);
  return text('reportedOfSome', { price: price(row.reportedMicros), count: row.reportedSamples, samples: numbers.format(row.reportedSamples) });
}

const dollars = (micros: number) => micros / 1_000_000;

/** The columns of what each prompt cost on each engine; the amounts are exported as numbers of US dollars. */
function sampleColumns(titles: () => ReadonlyMap<string, string>): Column<SpendRowView>[] {
  const engineOf = (row: SpendRowView) => titles().get(row.route) ?? row.route;
  return [
    { id: 'prompt', label: text('prompt'), value: (row) => row.prompt, always: true, cell: (row) => <span title={row.prompt}>{row.prompt}</span> },
    { id: 'engine', label: text('engine'), value: engineOf, kind: 'choice' },
    { id: 'samples', label: text('samplesAsked'), value: (row) => row.samples, kind: 'number' },
    { id: 'estimate', label: text('estimate'), value: (row) => dollars(row.estimateMicros), kind: 'number', cell: (row) => price(row.estimateMicros) },
    {
      id: 'reported',
      label: text('reported'),
      value: (row) => (row.reportedSamples > 0 ? dollars(row.reportedMicros) : null),
      kind: 'number',
      cell: reportedOf,
    },
    { id: 'counted', label: text('counted'), value: (row) => dollars(row.countedMicros), kind: 'number', cell: (row) => price(row.countedMicros) },
  ];
}

function CallRows(props: { calls: readonly CallsView[] }) {
  return (
    <Show when={props.calls.length > 0} fallback={<p class={styles.muted}>{text('noCalls')}</p>}>
      <table class={styles.slots}>
        <caption class={styles.offscreen}>{text('callList')}</caption>
        <thead>
          <tr>
            <th scope="col">{text('callKind')}</th>
            <th scope="col" class={styles.amount}>{text('calls')}</th>
            <th scope="col" class={styles.amount}>{text('callsCost')}</th>
          </tr>
        </thead>
        <tbody>
          <For each={props.calls}>
            {(call) => (
              <tr>
                <td>{kindName(call.kind)}</td>
                <td class={styles.amount}>{numbers.format(call.calls)}</td>
                <td class={styles.amount}>{price(call.priceMicros)}</td>
              </tr>
            )}
          </For>
        </tbody>
      </table>
    </Show>
  );
}

/** What a project spent on visibility in a month: each prompt on each engine, estimated and reported, and the model calls. */
export default function Cost(props: SectionProps) {
  const id = () => props.project.id;
  const engines = query(() => ({ key: ['visibility', 'engines', id()], read: (signal) => listVisibilityEngines({ path: { id: id() }, signal }) }));
  const titles = () => new Map((engines.data()?.engines ?? []).map((engine) => [engine.route, engine.title]));
  const columns = sampleColumns(titles);
  const [chosen, setChosen] = createSignal<string>();
  const spend = query(() => {
    const month = chosen();
    return {
      key: ['visibility', 'spend', id(), month ?? 'current'],
      read: (signal: AbortSignal) => getVisibilitySpend({ path: { id: id() }, query: month ? { month } : {}, signal }),
    };
  });
  // The server's clock says which month is this one; the list of months starts there.
  const [current, setCurrent] = createSignal<string>();
  createEffect(
    () => spend.data()?.month,
    (shown) => {
      if (shown && !current()) setCurrent(shown);
    },
  );
  const months = createMemo(() => {
    const now = current();
    return now ? lastMonths(now) : [];
  });
  const month = () => chosen() ?? current() ?? '';
  const monthLabel = () => months().find((one) => one.value === month())?.label ?? month();
  return (
    <div class={styles.page}>
      <Notices project={id()} base={props.base} open="cost" />
      <div class={styles.top}>
        <section class={styles.asked} aria-label={text('spendOfMonth')} aria-live="polite">
          <Show when={spend.data()} fallback={<p class={styles.muted}>{text('spendLoading')}</p>}>
            {(found) => (
              <>
                <p class={styles.figure}>{text('spentInMonth', { price: price(found().totalMicros), month: monthLabel() })}</p>
                <p class={styles.muted}>
                  {text('spentLine', { samples: price(found().samplesMicros), calls: price(found().callsMicros) })}
                  <Show when={found().deletedMicros > 0}> {text('spentDeleted', { price: price(found().deletedMicros) })}</Show>
                </p>
              </>
            )}
          </Show>
        </section>
        <div class={styles.filters}>
          <label>
            {text('month')}
            <NativeSelect value={month()} choices={months()} disabled={months().length === 0} onPick={(picked) => setChosen(picked)} />
          </label>
        </div>
      </div>
      <ErrorMessage error={spend.error()} />
      <section class="panel" aria-labelledby="visibility-spend-samples">
        <h2 id="visibility-spend-samples" class={styles.heading}>
          {text('samplesSpend')}
        </h2>
        <DataTable
          label={text('spendList')}
          fileName={`visibility-cost-${month()}`}
          rows={spend.data()?.rows ?? []}
          columns={columns}
          rowId={(row) => `${row.promptId} ${row.plugin} ${row.route}`}
          loading={spend.loading()}
          empty={text('noSpend')}
        />
        <div class={styles.notes}>
          <p>{text('countedNote')}</p>
        </div>
      </section>
      <section class="panel" aria-labelledby="visibility-spend-calls">
        <h2 id="visibility-spend-calls" class={styles.heading}>
          {text('callsSpend')}
        </h2>
        <Show when={!spend.loading()} fallback={<LoadingRows label={text('spendLoading')} rows={1} />}>
          <CallRows calls={spend.data()?.calls ?? []} />
        </Show>
      </section>
    </div>
  );
}
