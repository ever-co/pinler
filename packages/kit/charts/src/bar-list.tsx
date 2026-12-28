// SPDX-License-Identifier: Apache-2.0
import { kitTexts, Link } from '@ever-pinler/kit-ui';
import type { JSX } from '@solidjs/web';
import { createMemo, createSignal, For, Show } from 'solid-js';
import { inFull } from './data/numbers.ts';
import type { Slot } from './data/series.ts';
import { type ChartBase, ChartFrame, formatsOf, type TableView } from './frame/chart-frame.tsx';
import hues from './frame/hues.module.css';
import styles from './small/small.module.css';

const { text } = kitTexts;

export interface BarListItem {
  id: string;
  label: string;
  value: number;
  /** Opens the thing the row names. */
  href?: string;
  /** A few muted words after the amount, as a change. */
  detail?: string;
}

export interface BarListProps extends ChartBase {
  items: readonly BarListItem[];
  /** How many rows stand there before "Show all". */
  limit?: number;
  /** The colour of the bars: one, since they are one kind of thing. */
  slot?: Slot;
  /** The name of the column of names in the table. */
  nameLabel?: string;
}

function Bar(props: { value: number; most: number; slot: Slot }) {
  const width = () => (props.most > 0 ? Math.max(0, (props.value / props.most) * 100) : 0);
  return (
    <svg class={[styles.bar, hues[`slot${props.slot}`]]} aria-hidden="true">
      <rect class={styles.track} width="100%" height="6" rx="3" />
      <Show when={width() > 0}>
        <rect class={hues.fill} width={`${width()}%`} height="6" rx="3" />
        <rect class={hues.fill} width={`${Math.min(width(), 1)}%`} height="6" />
      </Show>
    </svg>
  );
}

function Name(props: { item: BarListItem }): JSX.Element {
  return (
    <Show when={props.item.href} fallback={<span class={styles.name}>{props.item.label}</span>}>
      {(href) => (
        <Link class={[styles.name, 'row-title']} href={href()}>
          {props.item.label}
        </Link>
      )}
    </Show>
  );
}

/** A ranking: the names of the largest amounts, largest first, each with a thin bar to compare them by eye. */
export function BarList(props: BarListProps) {
  const [all, setAll] = createSignal(false);
  const formats = () => formatsOf(props);
  const ranked = createMemo(() => props.items.toSorted((one, other) => other.value - one.value));
  const limit = () => props.limit ?? 8;
  const shown = () => (all() ? ranked() : ranked().slice(0, limit()));
  const most = () => ranked()[0]?.value ?? 0;
  const amount = (value: number) => inFull(value, formats(), props.numbers);
  const table = (): TableView => ({
    head: [props.nameLabel ?? text('name'), text('amount')],
    rows: ranked().map((item) => ({ name: item.label, cells: [amount(item.value)] })),
  });
  return (
    <ChartFrame {...props} measured={props.items.length} table={table}>
      <ol class={styles.list}>
        <For each={shown()}>
          {(item) => (
            <li class={styles.row}>
              <Name item={item} />
              <span class={styles.amount}>
                {amount(item.value)}
                <Show when={item.detail}>
                  <span class={styles.detail}>{item.detail}</span>
                </Show>
              </span>
              <Bar value={item.value} most={most()} slot={props.slot ?? 1} />
            </li>
          )}
        </For>
      </ol>
      <Show when={ranked().length > limit()}>
        <button type="button" class={['text-button', styles.more]} onClick={() => setAll((open) => !open)}>
          {all() ? text('showFewer') : text('showAll', { count: ranked().length })}
        </button>
      </Show>
    </ChartFrame>
  );
}
