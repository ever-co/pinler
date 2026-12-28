// SPDX-License-Identifier: Apache-2.0
import { kitTexts } from '@ever-pinler/kit-ui';
import { type Formats, inBrowserLanguage } from '@ever-pinler/runtime-strings';
import type { JSX } from '@solidjs/web';
import { createSignal, createUniqueId, Match, Show, Switch } from 'solid-js';
import type { NumberStyle } from '../data/numbers.ts';
import styles from './chart.module.css';

const { text } = kitTexts;

/** How tall a plot is: 160, 240 or 320 pixels. */
export type Size = 'small' | 'medium' | 'large';

/** What every chart takes beside its data. */
export interface ChartBase {
  title: string;
  /** One line under the title: what is counted, over which period, from where. */
  note?: string;
  /** The level of the title among the headings of the page. */
  level?: 2 | 3;
  /** The first read is under way: the chart keeps its place and says so. */
  loading?: boolean;
  /** Another period is being read: the chart stays, dimmed, until it is there. */
  updating?: boolean;
  /** What stands there when nothing was measured. The kit has a sentence for it. */
  empty?: string;
  /** How many measured places a trend needs before it is drawn. */
  needed?: number;
  /** Prints the table under the chart, for reports. */
  printTable?: boolean;
  /** Links or buttons beside the title. */
  actions?: JSX.Element;
  /** Dates and numbers in the browser's language, unless a screen keeps fixed English. */
  formats?: Formats;
  numbers?: NumberStyle;
  size?: Size;
}

export const formatsOf = (props: { formats?: Formats }) => props.formats ?? inBrowserLanguage;

/**
 * The cells of the table that stands for a chart: a name for each row, then one text for each column. `words` heads a last
 * column with sentences instead of numbers.
 */
export interface TableView {
  head: readonly string[];
  words?: string;
  rows: readonly { name: string; cells: readonly string[]; words?: string }[];
}

interface FrameProps extends ChartBase {
  /** At how many places something was measured. */
  measured: number;
  legend?: JSX.Element;
  table: () => TableView;
  children: JSX.Element;
}

function Heading(props: { id: string; level?: 2 | 3; children: string }) {
  return (
    <Show when={props.level === 2} fallback={<h3 id={props.id}>{props.children}</h3>}>
      <h2 id={props.id}>{props.children}</h2>
    </Show>
  );
}

/** The table a person can read instead of the chart. Its numbers are written in full. */
export function ValueTable(props: { title: string; view: TableView }) {
  return (
    <div class="table-scroll">
      <table class={styles.table} aria-label={props.title}>
        <thead>
          <tr>
            <th scope="col">{props.view.head[0]}</th>
            {props.view.head.slice(1).map((name) => (
              <th scope="col" class={styles.number}>
                {name}
              </th>
            ))}
            <Show when={props.view.words}>{(words) => <th scope="col">{words()}</th>}</Show>
          </tr>
        </thead>
        <tbody>
          {props.view.rows.map((row) => (
            <tr>
              <th scope="row">{row.name}</th>
              {row.cells.map((cell) => (
                <td class={styles.number}>{cell}</td>
              ))}
              <Show when={props.view.words}>
                <td class={styles.words}>{row.words}</td>
              </Show>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function State(props: { size: Size; children: JSX.Element; status?: boolean }) {
  return (
    <div class={[styles.state, styles[props.size]]} role={props.status ? 'status' : undefined}>
      {props.children}
    </div>
  );
}

/** While the values are read: the lines of the plot in grey, the words for screen readers only. */
function Reading(props: { size: Size; children: JSX.Element }) {
  return (
    <div class={[styles.reading, styles[props.size]]} role="status">
      <span class={styles.hidden}>{props.children}</span>
    </div>
  );
}

/**
 * What every chart has around its plot: the title, the legend, the states before there is something to draw, and the
 * table a person can switch to, or print beside the chart.
 */
export function ChartFrame(props: FrameProps) {
  const titleId = createUniqueId();
  const [asTable, setAsTable] = createSignal(false);
  const size = () => props.size ?? 'medium';
  const needed = () => props.needed ?? 1;
  const isEmpty = () => props.measured === 0;
  const isShort = () => props.measured < needed();
  const hasData = () => !props.loading && !isEmpty();
  return (
    <figure class={styles.figure} aria-labelledby={titleId}>
      <figcaption class={styles.head}>
        <div class={styles.heading}>
          <Heading id={titleId} level={props.level}>
            {props.title}
          </Heading>
          <Show when={props.note}>{(note) => <p class={styles.note}>{note()}</p>}</Show>
        </div>
        <div class={styles.tools}>
          {props.actions}
          <Show when={hasData()}>
            <button type="button" class="text-button" onClick={() => setAsTable((shown) => !shown)}>
              {asTable() ? text('showChart') : text('showTable')}
            </button>
          </Show>
        </div>
      </figcaption>
      <Show when={hasData() && !asTable() && !isShort()}>{props.legend}</Show>
      <div class={[styles.body, props.updating ? styles.updating : undefined]} aria-busy={props.updating ? 'true' : 'false'}>
        <Switch>
          <Match when={props.loading}>
            <Reading size={size()}>{text('chartLoading')}</Reading>
          </Match>
          <Match when={isEmpty()}>
            <State size={size()}>{props.empty ?? text('nothingMeasured')}</State>
          </Match>
          <Match when={asTable()}>
            <ValueTable title={props.title} view={props.table()} />
          </Match>
          <Match when={isShort()}>
            <State size={size()}>
              <strong>{text('notEnough')}</strong>
              <span>{text('notEnoughCount', { needed: needed(), count: props.measured })}</span>
            </State>
          </Match>
          <Match when={true}>{props.children}</Match>
        </Switch>
      </div>
      <Show when={props.printTable && hasData() && !asTable()}>
        <div class={styles.printOnly}>
          <ValueTable title={props.title} view={props.table()} />
        </div>
      </Show>
    </figure>
  );
}
