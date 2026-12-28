// SPDX-License-Identifier: Apache-2.0
import type { JSX } from '@solidjs/web';
import { For, Show } from 'solid-js';
import type { Hue } from '../data/series.ts';
import styles from './chart.module.css';
import { Key, type Mark } from './legend.tsx';

export interface TipRow {
  id: string;
  label: string;
  value: string;
  hue: Hue;
  mark: Mark;
  dashed?: boolean;
}

const width = 228;
const apart = 12;

interface TipProps {
  /** Where the place is, in the pixels of the plot. */
  x: number;
  top: number;
  height: number;
  /** The right edge of the plot: a tooltip that would cross it opens to the left. */
  edge: number;
  title: string;
  rows: readonly TipRow[];
  note?: string;
  children?: JSX.Element;
}

/**
 * The values of one place. It is drawn inside the plot, beside the place, so it needs no position of its own on the
 * page. Screen readers hear the same sentence from the slider, so the drawing is hidden from them.
 */
export function Tip(props: TipProps) {
  const opensLeft = () => props.x + apart + width > props.edge;
  const left = () => (opensLeft() ? props.x - apart - width : props.x + apart);
  return (
    <foreignObject x={Math.max(0, left())} y={props.top} width={width} height={props.height} aria-hidden="true">
      <div class={[styles.tip, opensLeft() ? styles.tipEnd : undefined]}>
        <p>{props.title}</p>
        <For each={props.rows}>
          {(row) => (
            <div class={styles.tipRow}>
              <Key hue={row.hue} mark={row.mark} dashed={row.dashed} />
              <strong>{row.value}</strong>
              <span>{row.label}</span>
            </div>
          )}
        </For>
        <Show when={props.note}>
          <p>{props.note}</p>
        </Show>
        {props.children}
      </div>
    </foreignObject>
  );
}
