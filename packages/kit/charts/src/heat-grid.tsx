// SPDX-License-Identifier: Apache-2.0
import { kitTexts } from '@ever-pinler/kit-ui';
import { createMemo, createSignal, For, Show } from 'solid-js';
import { inFull } from './data/numbers.ts';
import { isMeasured, largest, type Value } from './data/series.ts';
import { type ChartBase, ChartFrame, formatsOf, type TableView } from './frame/chart-frame.tsx';
import styles from './heat/heat.module.css';

const { text } = kitTexts;

export interface HeatGridProps extends ChartBase {
  /** The names of the rows, as the days of a week. */
  rows: readonly string[];
  /** The names of the columns, as the hours of a day. */
  columns: readonly string[];
  /** One list for each row, one value for each column. `null` where nothing was measured. */
  values: readonly (readonly Value[])[];
  /** What a value counts, for the sentence of a cell: "clicks". */
  unit?: string;
}

export const levelCount = 7;

/** The level of a value, 1 to 7 from the largest value of the grid. 0 is a level of its own. */
export function levelOf(value: number, most: number): number {
  if (value <= 0 || most <= 0) return 0;
  return Math.max(1, Math.ceil((value / most) * levelCount));
}

interface Cell {
  row: number;
  column: number;
}

const moves: Record<string, Cell> = {
  ArrowRight: { row: 0, column: 1 },
  ArrowLeft: { row: 0, column: -1 },
  ArrowDown: { row: 1, column: 0 },
  ArrowUp: { row: -1, column: 0 },
};

/** When something happens: a value in each cell of a grid, darker for more. */
export function HeatGrid(props: HeatGridProps) {
  const [focused, setFocused] = createSignal<Cell>({ row: 0, column: 0 });
  const [shown, setShown] = createSignal<Cell>();
  const formats = () => formatsOf(props);
  const most = createMemo(() => largest(props.values.flat()) ?? 0);
  const measured = createMemo(() => props.values.flat().filter(isMeasured).length);
  const valueAt = (cell: Cell) => props.values[cell.row]?.[cell.column] ?? null;
  const valueText = (value: Value) => (isMeasured(value) ? inFull(value, formats(), props.numbers) : text('notMeasured'));
  const sentence = (cell: Cell) => {
    const value = valueText(valueAt(cell));
    const unit = isMeasured(valueAt(cell)) && props.unit ? ` ${props.unit}` : '';
    return `${props.rows[cell.row]}, ${props.columns[cell.column]}: ${value}${unit}`;
  };
  const levelClass = (value: Value) => {
    if (!isMeasured(value)) return styles.notMeasured;
    return styles[`level${levelOf(value, most())}`];
  };
  const isFocused = (cell: Cell) => focused().row === cell.row && focused().column === cell.column;
  const isShown = (cell: Cell) => shown()?.row === cell.row && shown()?.column === cell.column;
  // Every third name is enough when the columns are many.
  const isNamed = (column: number) => props.columns.length <= 12 || column % 3 === 0;
  const elements = new Map<string, HTMLElement>();
  const keyOf = (cell: Cell) => `${cell.row}:${cell.column}`;

  function move(event: KeyboardEvent) {
    const by = moves[event.key];
    const isHome = event.key === 'Home';
    const isEnd = event.key === 'End';
    if (event.key === 'Escape') {
      setShown(undefined);
      return;
    }
    if (!by && !isHome && !isEnd) return;
    event.preventDefault();
    const from = focused();
    const lastColumn = props.columns.length - 1;
    const lastRow = props.rows.length - 1;
    let next: Cell = { row: from.row, column: isHome ? 0 : lastColumn };
    if (by) {
      const row = Math.min(lastRow, Math.max(0, from.row + by.row));
      const column = Math.min(lastColumn, Math.max(0, from.column + by.column));
      next = { row, column };
    }
    setFocused(next);
    setShown(next);
    elements.get(keyOf(next))?.focus();
  }

  const table = (): TableView => ({
    head: ['', ...props.columns],
    rows: props.rows.map((name, row) => ({
      name,
      cells: props.columns.map((_column, column) => inFull(valueAt({ row, column }), formats(), props.numbers)),
    })),
  });

  return (
    <ChartFrame
      {...props}
      measured={measured()}
      table={table}
      legend={
        <div class={styles.scale} aria-hidden="true">
          <span>{text('less')}</span>
          <span class={[styles.swatch, styles.level0]} />
          <For each={[1, 2, 3, 4, 5, 6, 7]}>{(level) => <span class={[styles.swatch, styles[`level${level}`]]} />}</For>
          <span>{text('more')}</span>
          <span class={[styles.swatch, styles.notMeasured]} />
          <span>{text('notMeasured')}</span>
        </div>
      }
    >
      <div class={styles.grid} role="grid" aria-label={props.title} onKeyDown={move} onPointerLeave={() => setShown(undefined)}>
        <div class={styles.row} role="row">
          <span class={styles.corner} role="columnheader" />
          <For each={props.columns}>
            {(name, column) => (
              <span class={styles.columnName} role="columnheader" aria-label={name}>
                {isNamed(column()) ? name : ''}
              </span>
            )}
          </For>
        </div>
        <For each={props.rows}>
          {(name, row) => (
            <div class={styles.row} role="row">
              <span class={styles.rowName} role="rowheader">
                {name}
              </span>
              <For each={props.columns}>
                {(_column, column) => (
                  <span
                    ref={(element) => {
                      elements.set(keyOf({ row: row(), column: column() }), element);
                    }}
                    class={[styles.cell, levelClass(valueAt({ row: row(), column: column() })), column() * 2 >= props.columns.length ? styles.late : undefined]}
                    role="gridcell"
                    tabindex={isFocused({ row: row(), column: column() }) ? '0' : '-1'}
                    aria-label={sentence({ row: row(), column: column() })}
                    onFocus={() => {
                      setFocused({ row: row(), column: column() });
                      setShown({ row: row(), column: column() });
                    }}
                    onBlur={() => setShown(undefined)}
                    onPointerEnter={() => setShown({ row: row(), column: column() })}
                  >
                    <span class={styles.number} aria-hidden="true">
                      {isMeasured(valueAt({ row: row(), column: column() })) ? valueText(valueAt({ row: row(), column: column() })) : ''}
                    </span>
                    <Show when={isShown({ row: row(), column: column() })}>
                      <span class={styles.tip} aria-hidden="true">
                        {sentence({ row: row(), column: column() })}
                      </span>
                    </Show>
                  </span>
                )}
              </For>
            </div>
          )}
        </For>
      </div>
    </ChartFrame>
  );
}
