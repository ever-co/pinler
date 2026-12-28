// SPDX-License-Identifier: Apache-2.0
import { kitTexts } from '@ever-pinler/kit-ui';
import type { Formats } from '@ever-pinler/runtime-strings';
import { For, Show } from 'solid-js';
import type { DayMark, Sign } from '../data/day-marks.ts';
import { nameOfDay, type Step } from '../data/days.ts';
import styles from '../frame/chart.module.css';

const { text } = kitTexts;

/** The room under the plot in which the signs stand, in pixels. */
export const laneHeight = 20;
/** The least room between the middles of two signs: the width of one with two figures. */
export const signsApart = 20;

const mostWords = 3;

function Shape(props: { x: number; y: number; isNote: boolean; isActive?: boolean }) {
  const look = () => [styles.sign, props.isActive ? styles.signActive : undefined];
  const corners = () => [
    [props.x, props.y - 5],
    [props.x + 5, props.y],
    [props.x, props.y + 5],
    [props.x - 5, props.y],
  ];
  return (
    <Show when={props.isNote} fallback={<circle class={look()} cx={props.x} cy={props.y} r="4" />}>
      <polygon class={look()} points={corners().join(' ')} />
    </Show>
  );
}

/** Several marks as one sign, with how many they are. */
function Crowd(props: { x: number; y: number; count: number; isActive: boolean }) {
  const width = () => (props.count > 9 ? 20 : 16);
  return (
    <g class={props.isActive ? styles.signActive : undefined}>
      <rect class={styles.sign} x={props.x - width() / 2} y={props.y - 7} width={width()} height="14" rx="7" />
      <text class={styles.signCount} x={props.x} y={props.y} text-anchor="middle" dominant-baseline="central">
        {props.count}
      </text>
    </g>
  );
}

/** The signs under the plot. The one of the place a person looks at is filled. */
export function Signs(props: { signs: readonly Sign[]; y: number; active: number | undefined }) {
  const isActive = (sign: Sign) => props.active !== undefined && sign.places.includes(props.active);
  return (
    <For each={props.signs}>
      {(sign) => (
        <Show
          when={sign.marks.length > 1}
          fallback={<Shape x={sign.x} y={props.y} isNote={sign.marks[0]?.kind === 'note'} isActive={isActive(sign)} />}
        >
          <Crowd x={sign.x} y={props.y} count={sign.marks.length} isActive={isActive(sign)} />
        </Show>
      )}
    </For>
  );
}

/** The words of a mark. A week or a month has several days, so there the day stands before them. */
export function wordsOf(mark: DayMark, step: Step, formats: Formats): string {
  if (step === 'day') return mark.words;
  return `${nameOfDay(mark.day, 'day', formats)}: ${mark.words}`;
}

/** What happened at a place, in its tooltip. The table under the chart has all of it. */
export function MarkWords(props: { words: readonly string[] }) {
  const rest = () => props.words.length - mostWords;
  return (
    <ul class={styles.tipMarks}>
      <For each={props.words.slice(0, mostWords)}>{(words) => <li>{words}</li>}</For>
      <Show when={rest() > 0}>
        <li>{text('moreMarks', { count: rest() })}</li>
      </Show>
    </ul>
  );
}

/** What the signs are, for the legend. */
export function MarkKeys(props: { marks: readonly DayMark[] }) {
  const has = (isNote: boolean) => props.marks.some(({ kind }) => (kind === 'note') === isNote);
  const key = (isNote: boolean) => (
    <svg class={styles.key} viewBox="0 0 16 10" aria-hidden="true">
      <Shape x={8} y={5} isNote={isNote} />
    </svg>
  );
  return (
    <>
      <Show when={has(false)}>
        <li>
          {key(false)}
          {text('whatHappened')}
        </li>
      </Show>
      <Show when={has(true)}>
        <li>
          {key(true)}
          {text('noteOfDay')}
        </li>
      </Show>
    </>
  );
}
