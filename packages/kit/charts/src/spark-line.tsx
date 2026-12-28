// SPDX-License-Identifier: Apache-2.0
import { kitTexts } from '@ever-pinler/kit-ui';
import { line } from 'd3-shape';
import { For, Show } from 'solid-js';
import { inFull, type NumberStyle } from './data/numbers.ts';
import { scaleFor } from './data/scale.ts';
import { isMeasured, largest, lonePlaces, type Slot, type Value } from './data/series.ts';
import { formatsOf } from './frame/chart-frame.tsx';
import type { Formats } from '@ever-pinler/runtime-strings';
import hues from './frame/hues.module.css';
import styles from './small/small.module.css';

const { text } = kitTexts;

export interface SparkLineProps {
  /** What the line counts, for the sentence a screen reader says. */
  label: string;
  values: readonly Value[];
  slot?: Slot;
  ranks?: boolean;
  /** Where the line's room ends, as 1 for a share: it then begins at 0, so lines side by side compare. */
  end?: number;
  numbers?: NumberStyle;
  formats?: Formats;
}

const width = 100;
const height = 32;

function firstOf(values: readonly Value[]) {
  return values.find(isMeasured);
}

function lastOf(values: readonly Value[]) {
  return values.findLast(isMeasured);
}

/** The shape of a trend in little room, beside the number it belongs to. It has no axis, so it names no values itself. */
export function SparkLine(props: SparkLineProps) {
  const scale = () => scaleFor({ values: props.values, height: height - 4, ranks: props.ranks, end: props.end, close: props.end === undefined });
  const xAt = (place: number) => (props.values.length > 1 ? (place / (props.values.length - 1)) * width : width / 2);
  const yAt = (value: number) => 2 + scale().at(value);
  const path = () =>
    line<Value>()
      .defined(isMeasured)
      .x((_value, place) => xAt(place))
      .y((value) => yAt(value ?? 0))(props.values) ?? '';
  const summary = () => {
    const formats = formatsOf(props);
    const first = inFull(firstOf(props.values), formats, props.numbers);
    const last = inFull(lastOf(props.values), formats, props.numbers);
    return text('trendOf', { name: props.label, first, last });
  };
  return (
    <Show when={largest(props.values) !== undefined}>
      <svg
        class={[styles.spark, hues[`slot${props.slot ?? 1}`]]}
        viewBox={`0 0 ${width} ${height}`}
        preserveAspectRatio="none"
        role="img"
        aria-label={summary()}
      >
        <path class={hues.stroke} d={path()} />
        <For each={lonePlaces(props.values)}>
          {(place) => (
            <line
              class={hues.stroke}
              x1={xAt(place) - 0.5}
              x2={xAt(place) + 0.5}
              y1={yAt(props.values[place] ?? 0)}
              y2={yAt(props.values[place] ?? 0)}
            />
          )}
        </For>
      </svg>
    </Show>
  );
}
