// SPDX-License-Identifier: Apache-2.0
// What a table shows of its rows, as plain data: which columns, in which order, sorted by what, filtered how. A view
// can be saved under a name and comes back the same.
import type { Formats } from '@ever-pinler/runtime-strings';
import type { JSX } from '@solidjs/web';

export type CellValue = string | number | null | undefined;

export interface Column<Row> {
  id: string;
  label: string;
  /** The value that is sorted, filtered, copied and exported. */
  value: (row: Row) => CellValue;
  /** What the cell shows, when it is more than the value as text: a link, a state. */
  cell?: (row: Row) => JSX.Element;
  /** Numbers stand on the right and filter by a range. Choices filter by ticking them. */
  kind?: 'text' | 'number' | 'choice';
  numbers?: Intl.NumberFormatOptions;
  /** True by default. */
  sortable?: boolean;
  filterable?: boolean;
  /**
   * What a person types here can be the name or the mail address of somebody. It stays out of the address of the page, and
   * so out of the history of the browser and the logs on the way. A reload forgets it.
   */
  personal?: boolean;
  /** What a choice can be, where the rows of one page do not hold every value. */
  choices?: readonly string[];
  /** Hidden until a person shows it. */
  hidden?: boolean;
  /** Always shown, as the name of a row. The first column of this kind stays in place when the table scrolls sideways. */
  always?: boolean;
}

export type Direction = 'ascending' | 'descending';

export type Filter =
  | { column: string; kind: 'contains'; text: string }
  | { column: string; kind: 'range'; from?: number; to?: number }
  | { column: string; kind: 'oneOf'; values: readonly string[] };

export interface View {
  /** The shown columns, in their order. */
  columns: readonly string[];
  sort?: { column: string; direction: Direction };
  filters: readonly Filter[];
}

export interface Preset {
  id: string;
  name: string;
  view: View;
  /** Saved by a person, and so it can be removed. */
  saved?: boolean;
}

export function standardView<Row>(columns: readonly Column<Row>[]): View {
  return { columns: columns.filter(({ hidden }) => !hidden).map(({ id }) => id), filters: [] };
}

/** A long list opens with this many columns, and a person adds the others. */
const mostAtFirst = 7;

/** The first view of a list the server keeps. */
export function servedView<Row>(columns: readonly Column<Row>[]): View {
  return { columns: standardView(columns).columns.slice(0, mostAtFirst), filters: [] };
}

export function shownColumns<Row>(columns: readonly Column<Row>[], view: View): Column<Row>[] {
  const byId = new Map(columns.map((column) => [column.id, column]));
  const always = columns.filter((column) => column.always && !view.columns.includes(column.id));
  const chosen = view.columns.map((id) => byId.get(id)).filter((column) => column !== undefined);
  return [...always, ...chosen];
}

export function cellText<Row>(column: Column<Row>, row: Row, formats: Formats): string {
  const value = column.value(row);
  if (value === null || value === undefined) return '';
  if (typeof value === 'number') return formats.number(value, column.numbers);
  return value;
}

function holds<Row>(filter: Filter, column: Column<Row>, row: Row): boolean {
  const value = column.value(row);
  if (filter.kind === 'contains') return String(value ?? '').toLocaleLowerCase().includes(filter.text.toLocaleLowerCase());
  if (filter.kind === 'oneOf') return filter.values.length === 0 || filter.values.includes(String(value ?? ''));
  if (typeof value !== 'number') return false;
  const aboveFrom = filter.from === undefined || value >= filter.from;
  const belowTo = filter.to === undefined || value <= filter.to;
  return aboveFrom && belowTo;
}

/** A filter that asks nothing: no text, no bounds, nothing ticked. */
export function isEmptyFilter(filter: Filter): boolean {
  if (filter.kind === 'contains') return filter.text.trim() === '';
  if (filter.kind === 'oneOf') return filter.values.length === 0;
  return filter.from === undefined && filter.to === undefined;
}

export function filterRows<Row>(rows: readonly Row[], columns: readonly Column<Row>[], filters: readonly Filter[]): readonly Row[] {
  const byId = new Map(columns.map((column) => [column.id, column]));
  const asked = filters.filter((filter) => !isEmptyFilter(filter) && byId.has(filter.column));
  if (asked.length === 0) return rows;
  return rows.filter((row) => asked.every((filter) => holds(filter, byId.get(filter.column) as Column<Row>, row)));
}

const words = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

/** Compares two values in the order of a column. An empty value comes last in both directions. */
export function compareValues(one: CellValue, other: CellValue, direction: Direction): number {
  const isOneEmpty = one === null || one === undefined || one === '';
  const isOtherEmpty = other === null || other === undefined || other === '';
  if (isOneEmpty || isOtherEmpty) return Number(isOneEmpty) - Number(isOtherEmpty);
  const sign = direction === 'ascending' ? 1 : -1;
  if (typeof one === 'number' && typeof other === 'number') return sign * (one - other);
  return sign * words.compare(String(one), String(other));
}

export function sortRows<Row>(rows: readonly Row[], columns: readonly Column<Row>[], sort: View['sort']): readonly Row[] {
  const column = columns.find(({ id }) => id === sort?.column);
  if (!sort || !column) return rows;
  return rows.toSorted((one, other) => compareValues(column.value(one), column.value(other), sort.direction));
}

/** The next order when a person picks a column: largest first for numbers, A to Z for words, then the other way, then none. */
export function nextSort<Row>(column: Column<Row>, sort: View['sort']): View['sort'] {
  const first: Direction = column.kind === 'number' ? 'descending' : 'ascending';
  const second: Direction = first === 'ascending' ? 'descending' : 'ascending';
  if (sort?.column !== column.id) return { column: column.id, direction: first };
  if (sort.direction === first) return { column: column.id, direction: second };
  return undefined;
}

/** The choices a column offers to filter by: those given, or every value its rows hold. */
export function choicesOf<Row>(column: Column<Row>, rows: readonly Row[]): readonly string[] {
  if (column.choices) return column.choices;
  const values = new Set<string>();
  for (const row of rows) {
    const value = column.value(row);
    if (value !== null && value !== undefined && value !== '') values.add(String(value));
  }
  return [...values].sort(words.compare);
}

/** Sets the filter of one column, or takes it away when it asks nothing. */
export function withFilter(view: View, filter: Filter): View {
  const others = view.filters.filter(({ column }) => column !== filter.column);
  const filters = isEmptyFilter(filter) ? others : [...others, filter];
  return { ...view, filters };
}

export function withoutFilter(view: View, column: string): View {
  return { ...view, filters: view.filters.filter((filter) => filter.column !== column) };
}

/** Shows or hides one column. A shown column goes back to its place among the others. */
export function withColumn<Row>(view: View, columns: readonly Column<Row>[], id: string, isShown: boolean): View {
  const wanted = new Set(view.columns);
  if (isShown) wanted.add(id);
  else wanted.delete(id);
  return { ...view, columns: columns.map((column) => column.id).filter((one) => wanted.has(one)) };
}

export function sameView(one: View, other: View): boolean {
  return JSON.stringify(one) === JSON.stringify(other);
}
