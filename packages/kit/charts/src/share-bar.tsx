// SPDX-License-Identifier: Apache-2.0
import { kitTexts } from '@ever-pinler/kit-ui';
import { createMemo, createSignal, For } from 'solid-js';
import { inFull, shares } from './data/numbers.ts';
import { huesOf, type Series, type Slot } from './data/series.ts';
import { type ChartBase, ChartFrame, formatsOf, type TableView } from './frame/chart-frame.tsx';
import hues from './frame/hues.module.css';
import { Key } from './frame/legend.tsx';
import styles from './small/small.module.css';

const { text } = kitTexts;

export interface SharePart {
  id: string;
  label: string;
  value: number;
  slot?: Slot;
  /** Everybody else, in grey. */
  rest?: boolean;
}

export interface ShareBarProps extends ChartBase {
  /** In the order they stand, which is also the order of the colours. */
  parts: readonly SharePart[];
  nameLabel?: string;
}

/** How one whole is shared out, as one bar and a list that names each part with its amount and its share. */
export function ShareBar(props: ShareBarProps) {
  const [lit, setLit] = createSignal<string>();
  const formats = () => formatsOf(props);
  const whole = createMemo(() => props.parts.reduce((sum, { value }) => sum + Math.max(0, value), 0));
  const partHues = createMemo(() =>
    huesOf(props.parts.map(({ id, label, slot, rest }): Series => ({ id, label, slot, tone: rest ? 'rest' : undefined, values: [] }))),
  );
  const placed = createMemo(() => {
    let before = 0;
    return props.parts.map((part) => {
      const portion = whole() > 0 ? Math.max(0, part.value) / whole() : 0;
      const start = before;
      before += portion;
      return { ...part, start, portion, hue: partHues().get(part.id) ?? 'rest' };
    });
  });
  const percent = (part: number) => `${part * 100}%`;
  const amount = (value: number) => inFull(value, formats(), props.numbers);
  const portion = (part: number) => inFull(part, formats(), shares);
  const table = (): TableView => ({
    head: [props.nameLabel ?? text('name'), text('amount'), text('share')],
    rows: placed().map((part) => ({ name: part.label, cells: [amount(part.value), portion(part.portion)] })),
  });
  const isDim = (id: string) => lit() !== undefined && lit() !== id;
  return (
    <ChartFrame {...props} measured={whole() > 0 ? props.parts.length : 0} table={table}>
      <svg class={styles.whole} aria-hidden="true">
        <For each={placed()}>
          {(part) => (
            <rect
              class={[hues[part.hue], hues.fill, isDim(part.id) ? styles.dim : undefined]}
              x={percent(part.start)}
              width={percent(part.portion)}
              height="12"
              onPointerEnter={() => setLit(part.id)}
              onPointerLeave={() => setLit(undefined)}
            />
          )}
        </For>
        <For each={placed().slice(1)}>
          {(part) => <line class={styles.separator} x1={percent(part.start)} x2={percent(part.start)} y1="0" y2="12" />}
        </For>
      </svg>
      <ul class={styles.parts}>
        <For each={placed()}>
          {(part) => (
            <li
              class={[styles.part, lit() === part.id ? styles.lit : undefined]}
              onPointerEnter={() => setLit(part.id)}
              onPointerLeave={() => setLit(undefined)}
            >
              <Key hue={part.hue} mark="block" />
              <span>{part.label}</span>
              <span class={styles.amount}>{amount(part.value)}</span>
              <span class={styles.portion}>{portion(part.portion)}</span>
            </li>
          )}
        </For>
      </ul>
    </ChartFrame>
  );
}
