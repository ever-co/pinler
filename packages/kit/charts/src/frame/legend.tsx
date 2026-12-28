// SPDX-License-Identifier: Apache-2.0
import { kitTexts } from '@ever-pinler/kit-ui';
import type { JSX } from '@solidjs/web';
import { For, Show } from 'solid-js';
import type { Hue } from '../data/series.ts';
import styles from './chart.module.css';
import hues from './hues.module.css';

const { text } = kitTexts;

/** The sign of a series in a legend and a tooltip: a short line for a line, a block for a bar or an area. */
export type Mark = 'line' | 'block' | 'gap';

export function Key(props: { hue: Hue | 'gap'; mark: Mark; dashed?: boolean }) {
  return (
    <svg class={[styles.key, hues[props.hue]]} viewBox="0 0 16 10" aria-hidden="true">
      <Show when={props.mark === 'line'}>
        <line class={[hues.stroke, props.dashed ? hues.dashed : undefined]} x1="1" y1="5" x2="15" y2="5" />
      </Show>
      <Show when={props.mark === 'block'}>
        <rect class={hues.fill} x="2" y="0" width="12" height="10" rx="2" />
      </Show>
      <Show when={props.mark === 'gap'}>
        <rect class={hues.gapKey} x="2" y="0" width="12" height="10" rx="2" />
      </Show>
    </svg>
  );
}

export interface LegendEntry {
  id: string;
  label: string;
  hue: Hue;
  mark: Mark;
  dashed?: boolean;
}

export interface LegendProps {
  entries: readonly LegendEntry[];
  /** With it, each entry is a button that hides or shows its series. */
  shown?: (id: string) => boolean;
  onToggle?: (id: string) => void;
  /** Adds the key of the hatching when a day was not measured. */
  hasGaps?: boolean;
  /** Entries of the chart's own, behind the others. */
  children?: JSX.Element;
}

function Entry(props: { entry: LegendEntry; shown?: (id: string) => boolean; onToggle?: (id: string) => void }) {
  const key = () => <Key hue={props.entry.hue} mark={props.entry.mark} dashed={props.entry.dashed} />;
  return (
    <Show
      when={props.onToggle}
      fallback={
        <li>
          {key()}
          {props.entry.label}
        </li>
      }
    >
      {(toggle) => (
        <li>
          <button
            type="button"
            aria-pressed={props.shown?.(props.entry.id) === false ? 'false' : 'true'}
            title={text(props.shown?.(props.entry.id) === false ? 'showSeries' : 'hideSeries', { name: props.entry.label })}
            onClick={() => toggle()(props.entry.id)}
          >
            {key()}
            {props.entry.label}
          </button>
        </li>
      )}
    </Show>
  );
}

/** Which colour is which series. Colour is never the only sign: the names stand beside it, and the table has them all. */
export function Legend(props: LegendProps) {
  return (
    <ul class={styles.legend}>
      <For each={props.entries}>{(entry) => <Entry entry={entry} shown={props.shown} onToggle={props.onToggle} />}</For>
      <Show when={props.hasGaps}>
        <li>
          <Key hue="gap" mark="gap" />
          {text('notMeasuredLegend')}
        </li>
      </Show>
      {props.children}
    </ul>
  );
}
