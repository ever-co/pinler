// SPDX-License-Identifier: Apache-2.0
// The view of a long list as it stands in the address, so a link, a reload and the button "back" bring the same rows.
// Each filter stands under the id of its column: `?country=Portugal&country=Spain&score=50..&sort=-score`. The filter of a
// personal column never does.
import { type Column, type Filter, isEmptyFilter, servedView, type View } from './model.ts';

/** The values of an address. `from`, `sort` and `columns` belong to the table, so no column has one of them as its id. */
export type AddressValues = Record<string, string | string[] | undefined>;

const valuesOf = (value: string | string[] | undefined) => (Array.isArray(value) ? value : [value ?? '']);

function wordOf(filter: Filter): string | string[] {
  if (filter.kind === 'contains') return filter.text;
  if (filter.kind === 'oneOf') return [...filter.values];
  return `${filter.from ?? ''}..${filter.to ?? ''}`;
}

function boundOf(word: string | undefined): number | undefined {
  const bound = Number(word);
  return word?.trim() && Number.isFinite(bound) ? bound : undefined;
}

function filterOf<Row>(column: Column<Row>, value: string | string[] | undefined): Filter {
  const words = valuesOf(value).filter((word) => word !== '');
  if (column.kind === 'choice') return { column: column.id, kind: 'oneOf', values: words };
  if (column.kind !== 'number') return { column: column.id, kind: 'contains', text: words[0] ?? '' };
  const [from, to] = (words[0] ?? '').split('..');
  return { column: column.id, kind: 'range', from: boundOf(from), to: boundOf(to) };
}

function sortOf<Row>(columns: readonly Column<Row>[], word: string): View['sort'] {
  const id = word.replace(/^-/, '');
  if (!columns.some((column) => column.id === id && column.sortable !== false)) return undefined;
  return { column: id, direction: word.startsWith('-') ? 'descending' : 'ascending' };
}

/** The view an address asks for. What it does not know is left out, so an old link still opens the list. */
export function viewFromAddress<Row>(address: Readonly<AddressValues>, columns: readonly Column<Row>[]): View {
  const known = new Set(columns.map(({ id }) => id));
  const named = (valuesOf(address.columns)[0] ?? '').split(',').filter((id) => known.has(id));
  const asked = columns.filter(({ filterable, personal }) => filterable && !personal);
  const filters = asked.map((column) => filterOf(column, address[column.id]));
  return {
    columns: named.length > 0 ? named : servedView(columns).columns,
    sort: sortOf(columns, valuesOf(address.sort)[0] ?? ''),
    filters: filters.filter((filter) => !isEmptyFilter(filter)),
  };
}

/** Whether a filter holds what a person typed about somebody. */
export function isPersonalFilter<Row>(filter: Filter, columns: readonly Column<Row>[]): boolean {
  return columns.some(({ id, personal }) => id === filter.column && personal === true);
}

/** What changes in the address with a view. The rows are then read from the first one, and other values stay. */
export function addressOfView<Row>(view: View, columns: readonly Column<Row>[]): AddressValues {
  const values: AddressValues = { from: undefined, sort: undefined, columns: undefined };
  for (const column of columns) if (column.filterable) values[column.id] = undefined;
  for (const filter of view.filters) if (!isPersonalFilter(filter, columns)) values[filter.column] = wordOf(filter);
  if (view.sort) values.sort = `${view.sort.direction === 'descending' ? '-' : ''}${view.sort.column}`;
  const isFirstView = view.columns.join() === servedView(columns).columns.join();
  if (!isFirstView) values.columns = view.columns.join(',');
  return values;
}

/** From which row the address reads the list. */
export function offsetFromAddress(address: Readonly<AddressValues>): number {
  const from = Number(valuesOf(address.from)[0]);
  return Number.isInteger(from) && from > 0 ? from : 0;
}
