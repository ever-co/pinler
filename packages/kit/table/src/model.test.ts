// SPDX-License-Identifier: Apache-2.0
import { inEnglish } from '@ever-pinler/runtime-strings';
import { expect, test } from 'vitest';
import {
  cellText,
  type Column,
  choicesOf,
  compareValues,
  filterRows,
  nextSort,
  sameView,
  shownColumns,
  sortRows,
  standardView,
  withColumn,
  withFilter,
  withoutFilter,
} from './model.ts';

interface Page {
  path: string;
  clicks: number | null;
  state: string;
}

const columns: Column<Page>[] = [
  { id: 'path', label: 'Page', value: (page) => page.path, always: true },
  { id: 'clicks', label: 'Clicks', value: (page) => page.clicks, kind: 'number' },
  { id: 'state', label: 'State', value: (page) => page.state, kind: 'choice', hidden: true },
];

const pages: Page[] = [
  { path: '/b', clicks: 12, state: 'indexed' },
  { path: '/a10', clicks: null, state: 'excluded' },
  { path: '/a9', clicks: 1200, state: 'indexed' },
  { path: '/C', clicks: 0, state: 'excluded' },
];

const paths = (rows: readonly Page[]) => rows.map(({ path }) => path);

test('the standard view shows every column that is not hidden', () => {
  const view = standardView(columns);
  expect(view).toEqual({ columns: ['path', 'clicks'], filters: [] });
  expect(shownColumns(columns, { columns: ['clicks'], filters: [] }).map(({ id }) => id)).toEqual(['path', 'clicks']);
});

test('a shown column goes back to its place', () => {
  const view = withColumn(standardView(columns), columns, 'state', true);
  expect(view.columns).toEqual(['path', 'clicks', 'state']);
  expect(withColumn(view, columns, 'clicks', false).columns).toEqual(['path', 'state']);
});

test('numbers sort as numbers, words as people read them, and empty values come last', () => {
  const byClicks = sortRows(pages, columns, { column: 'clicks', direction: 'descending' });
  expect(paths(byClicks)).toEqual(['/a9', '/b', '/C', '/a10']);
  const ascending = sortRows(pages, columns, { column: 'clicks', direction: 'ascending' });
  expect(paths(ascending)).toEqual(['/C', '/b', '/a9', '/a10']);
  expect(paths(sortRows(pages, columns, { column: 'path', direction: 'ascending' }))).toEqual(['/a9', '/a10', '/b', '/C']);
  expect(compareValues('', 'x', 'descending')).toBe(1);
  expect(sortRows(pages, columns, undefined)).toBe(pages);
});

test('a header goes from one order to the other and back to none', () => {
  const clicks = columns[1] as Column<Page>;
  const first = nextSort(clicks, undefined);
  expect(first).toEqual({ column: 'clicks', direction: 'descending' });
  const second = nextSort(clicks, first);
  expect(second).toEqual({ column: 'clicks', direction: 'ascending' });
  expect(nextSort(clicks, second)).toBeUndefined();
  expect(nextSort(columns[0] as Column<Page>, second)).toEqual({ column: 'path', direction: 'ascending' });
});

test('filters by text, by range and by choice hold together', () => {
  expect(paths(filterRows(pages, columns, [{ column: 'path', kind: 'contains', text: 'A' }]))).toEqual(['/a10', '/a9']);
  expect(paths(filterRows(pages, columns, [{ column: 'clicks', kind: 'range', from: 1, to: 100 }]))).toEqual(['/b']);
  expect(paths(filterRows(pages, columns, [{ column: 'clicks', kind: 'range', from: 0 }]))).toEqual(['/b', '/a9', '/C']);
  const both = filterRows(pages, columns, [
    { column: 'state', kind: 'oneOf', values: ['indexed'] },
    { column: 'clicks', kind: 'range', to: 100 },
  ]);
  expect(paths(both)).toEqual(['/b']);
  expect(filterRows(pages, columns, [{ column: 'path', kind: 'contains', text: ' ' }])).toBe(pages);
});

test('a filter that asks nothing is taken away', () => {
  const view = withFilter(standardView(columns), { column: 'path', kind: 'contains', text: 'blog' });
  expect(view.filters).toHaveLength(1);
  expect(withFilter(view, { column: 'path', kind: 'contains', text: '' }).filters).toHaveLength(0);
  expect(withoutFilter(view, 'path').filters).toHaveLength(0);
  expect(sameView(view, { ...view })).toBe(true);
});

test('the choices of a column, and the text of a cell', () => {
  expect(choicesOf(columns[2] as Column<Page>, pages)).toEqual(['excluded', 'indexed']);
  expect(cellText(columns[1] as Column<Page>, pages[2] as Page, inEnglish)).toBe('1,200');
  expect(cellText(columns[1] as Column<Page>, pages[1] as Page, inEnglish)).toBe('');
});
