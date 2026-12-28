// SPDX-License-Identifier: Apache-2.0
import { kitTexts } from '@ever-pinler/kit-ui';
import type { Formats } from '@ever-pinler/runtime-strings';
import { Match, Show, Switch } from 'solid-js';
import { type Difference, differenceOf, inFull, type NumberStyle } from './data/numbers.ts';
import type { Slot, Value } from './data/series.ts';
import { formatsOf } from './frame/chart-frame.tsx';
import styles from './small/small.module.css';
import { SparkLine } from './spark-line.tsx';

const { text } = kitTexts;

export interface StatTileProps {
  label: string;
  /** `null` when it was never measured, which is not the same as 0. */
  value: Value | undefined;
  /** The same number for the period before, to say how it changed. */
  before?: Value;
  /** What `before` is, as "the 30 days before". The change names it, so nobody guesses. */
  against?: string;
  /** `plain` tells the difference itself, as for positions and shares. */
  change?: 'relative' | 'plain';
  /** Which way is good. Positions get better when they go down. */
  better?: 'up' | 'down' | 'neither';
  numbers?: NumberStyle;
  formats?: Formats;
  /** The values of the period, drawn small under the number. */
  trend?: readonly Value[];
  slot?: Slot;
  ranks?: boolean;
  loading?: boolean;
}

function Arrow(props: { direction: Difference['direction'] }) {
  return (
    <Show when={props.direction !== 'same'}>
      <svg viewBox="0 0 10 10" aria-hidden="true">
        <path fill="currentColor" d={props.direction === 'up' ? 'M5 1.5 9 8H1z' : 'M5 8.5 9 2H1z'} />
      </svg>
    </Show>
  );
}

/** One number that matters, how it changed against the period before, and its trend if there is one. */
export function StatTile(props: StatTileProps) {
  const formats = () => formatsOf(props);
  const difference = () => {
    const now = props.value;
    const before = props.before;
    const canCompare = now !== null && now !== undefined && before !== null && before !== undefined;
    if (!canCompare) return undefined;
    return differenceOf(before, now, props.change ?? 'relative', formats(), props.numbers);
  };
  const tone = (direction: Difference['direction']) => {
    const better = props.better ?? 'up';
    if (direction === 'same' || better === 'neither') return undefined;
    return direction === better ? styles.good : styles.bad;
  };
  const sentence = (found: Difference) => {
    const against = props.against ?? '';
    if (found.direction === 'up') return text('higher', { amount: found.amount, against });
    if (found.direction === 'down') return text('lower', { amount: found.amount, against });
    return text('same', { against });
  };
  return (
    <div class={styles.tile}>
      <span class={styles.label}>{props.label}</span>
      <Switch>
        <Match when={props.loading}>
          <span class={styles.loadingValue} role="status" aria-label={text('chartLoading')} />
        </Match>
        <Match when={props.value === null || props.value === undefined}>
          <span class={styles.value}>{inFull(null, formats())}</span>
          <span class={styles.change}>{text('notMeasuredYet')}</span>
        </Match>
        <Match when={true}>
          <strong class={styles.value}>{inFull(props.value, formats(), props.numbers)}</strong>
          <Show when={props.against !== undefined}>
            <Show when={difference()} fallback={<span class={styles.change}>{text('nothingToCompare')}</span>}>
              {(found) => (
                <span class={[styles.change, tone(found().direction)]}>
                  <Arrow direction={found().direction} />
                  {sentence(found())}
                </span>
              )}
            </Show>
          </Show>
          <Show when={props.trend}>
            {(trend) => (
              <SparkLine label={props.label} values={trend()} slot={props.slot} ranks={props.ranks} numbers={props.numbers} formats={props.formats} />
            )}
          </Show>
        </Match>
      </Switch>
    </div>
  );
}
