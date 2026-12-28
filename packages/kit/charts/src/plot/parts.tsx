// SPDX-License-Identifier: Apache-2.0
import { For } from 'solid-js';
import { shortNameOfDay, type Day, type Step } from '../data/days.ts';
import type { Formats } from '@ever-pinler/runtime-strings';
import { namedPlaces } from '../data/scale.ts';
import type { Range } from '../data/series.ts';
import styles from '../frame/chart.module.css';

/** The room around the plot for the numbers and names of the axes, in pixels. */
export interface Margins {
  top: number;
  right: number;
  bottom: number;
  left: number;
}

/** About how wide a text of 12 pixels is: enough to keep numbers from the edge, without measuring them. */
export const widthOfText = (text: string) => Math.ceil(text.length * 6.8);

export const plotHeights = { small: 160, medium: 240, large: 320 } as const;

export function Hatching(props: { id: string }) {
  return (
    <defs>
      <pattern id={props.id} patternUnits="userSpaceOnUse" width="6" height="6" patternTransform="rotate(45)">
        <line class={styles.hatch} x1="0" y1="0" x2="0" y2="6" />
      </pattern>
    </defs>
  );
}

/** The places nobody measured, hatched over the whole height. */
export function Gaps(props: { id: string; ranges: readonly Range[]; from: (place: number) => number; to: (place: number) => number; top: number; height: number }) {
  return (
    <For each={props.ranges}>
      {(range) => (
        <rect
          x={props.from(range.first)}
          y={props.top}
          width={Math.max(2, props.to(range.last) - props.from(range.first))}
          height={props.height}
          fill={`url(#${props.id})`}
        />
      )}
    </For>
  );
}

interface ValueAxisProps {
  ticks: readonly number[];
  names: readonly string[];
  at: (value: number) => number;
  left: number;
  right: number;
}

/** Light lines across the plot with their numbers on the left. */
export function ValueAxis(props: ValueAxisProps) {
  return (
    <For each={props.ticks}>
      {(tick, index) => (
        <g>
          <line class={styles.grid} x1={props.left} x2={props.right} y1={props.at(tick)} y2={props.at(tick)} />
          <text x={props.left - 8} y={props.at(tick)} text-anchor="end" dominant-baseline="middle">
            {props.names[index()]}
          </text>
        </g>
      )}
    </For>
  );
}

interface TimeAxisProps {
  days: readonly Day[];
  step: Step;
  formats: Formats;
  at: (place: number) => number;
  left: number;
  right: number;
  y: number;
}

function anchorOf(x: number, left: number, right: number) {
  if (x - left < 24) return 'start';
  if (right - x < 24) return 'end';
  return 'middle';
}

/** The names of some days under the plot, evenly apart, the last one always. */
export function TimeAxis(props: TimeAxisProps) {
  const places = () => namedPlaces(props.days.length, props.right - props.left);
  return (
    <For each={places()}>
      {(place) => (
        <text x={props.at(place)} y={props.y} text-anchor={anchorOf(props.at(place), props.left, props.right)} dominant-baseline="hanging">
          {shortNameOfDay(props.days[place] ?? '', props.step, props.formats)}
        </text>
      )}
    </For>
  );
}
