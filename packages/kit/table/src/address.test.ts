// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { addressOfView, offsetFromAddress, viewFromAddress } from './address.ts';
import { type Column, servedView, type View } from './model.ts';

interface Person {
  name: string;
}
const column = (id: string, more: Partial<Column<Person>> = {}): Column<Person> => ({ id, label: id, value: () => null, filterable: true, ...more });
const columns = [
  column('name', { always: true }),
  column('country', { kind: 'choice' }),
  column('score', { kind: 'number' }),
  ...['a', 'b', 'c', 'd', 'e'].map((id) => column(id, { filterable: false })),
  column('note', { hidden: true, filterable: false, sortable: false }),
];
const first = ['name', 'country', 'score', 'a', 'b', 'c', 'd'];

test('a long list shows seven columns at first, and the rest by choice', () => {
  expect(servedView(columns)).toEqual({ columns: first, filters: [] });
});

test('a view comes back from its address as it was', () => {
  const view: View = {
    columns: ['name', 'score', 'note'],
    sort: { column: 'score', direction: 'descending' },
    filters: [
      { column: 'name', kind: 'contains', text: 'ines' },
      { column: 'country', kind: 'oneOf', values: ['Portugal', 'Spain'] },
      { column: 'score', kind: 'range', from: 50, to: undefined },
    ],
  };
  const address = addressOfView(view, columns);
  expect(address).toEqual({
    from: undefined,
    name: 'ines',
    country: ['Portugal', 'Spain'],
    score: '50..',
    sort: '-score',
    columns: 'name,score,note',
  });
  expect(viewFromAddress(address, columns)).toEqual(view);
});

test('what a person types about somebody stays out of the address, and an address that has it is not followed', () => {
  const people = [column('name', { personal: true }), column('country', { kind: 'choice' })];
  const view: View = {
    columns: ['name', 'country'],
    filters: [
      { column: 'name', kind: 'contains', text: 'ines' },
      { column: 'country', kind: 'oneOf', values: ['Portugal'] },
    ],
  };
  const address = addressOfView(view, people);
  expect(address).toEqual({ from: undefined, sort: undefined, columns: undefined, name: undefined, country: ['Portugal'] });
  expect(viewFromAddress({ ...address, name: 'ines' }, people).filters).toEqual([view.filters[1]]);
});

test('the first view leaves nothing in the address, and takes away what stood there', () => {
  expect(addressOfView(servedView(columns), columns)).toEqual({
    from: undefined,
    name: undefined,
    country: undefined,
    score: undefined,
    sort: undefined,
    columns: undefined,
  });
});

test('what an address says wrong is left out', () => {
  const view = viewFromAddress({ score: 'many..few', sort: 'note', columns: 'gone', country: '', other: 'x' }, columns);
  expect(view).toEqual({ columns: first, sort: undefined, filters: [] });
  expect(viewFromAddress({ sort: 'gone' }, columns).sort).toBeUndefined();
});

test('the place in the list is a whole number from the first row on', () => {
  expect(offsetFromAddress({ from: '100' })).toBe(100);
  for (const from of [undefined, '-50', '1.5', 'last']) expect(offsetFromAddress({ from })).toBe(0);
});
