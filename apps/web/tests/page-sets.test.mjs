import assert from 'node:assert/strict';
import { test } from 'node:test';
import { chunks, fieldTags, pageSetFacts, pageSetPath, parseTable, rowCells, rowsFromTable } from '../src/lib/page-sets.ts';

const fields = [
  { name: 'city', label: 'City', type: 'text', required: true },
  { name: 'shops', label: 'Barber shops', type: 'number', required: false },
  { name: 'streets', label: 'streets', type: 'list', required: false },
];

test('pasted comma separated text keeps quoted separators, quotes and line breaks', () => {
  const text = 'city,note\r\n"Leeds, West Yorkshire","He said ""yes"""\r\n\r\nYork,"two\nlines"\n';
  assert.deepEqual(parseTable(text), [
    { line: 1, cells: ['city', 'note'] },
    { line: 2, cells: ['Leeds, West Yorkshire', 'He said "yes"'] },
    { line: 4, cells: ['York', 'two\nlines'] },
  ]);
});

test('text copied from a spreadsheet is split on tabs', () => {
  assert.deepEqual(parseTable('City\tShops\nHull, East\t4'), [
    { line: 1, cells: ['City', 'Shops'] },
    { line: 2, cells: ['Hull, East', '4'] },
  ]);
});

test('columns match fields by name or label, lists split on a bar, empty cells stay out', () => {
  const text = 'CITY,Barber shops,streets,county\nLeeds,12,Briggate | Call Lane,West Yorkshire\nBath,,,\n';
  assert.deepEqual(rowsFromTable(text, fields), {
    rows: [{ city: 'Leeds', shops: '12', streets: ['Briggate', 'Call Lane'] }, { city: 'Bath' }],
    lines: [2, 3],
    ignored: ['county'],
  });
});

test('pasted text that names no field, or has no row, is refused with what to do', () => {
  assert.deepEqual(rowsFromTable('town,county\nLeeds,West', fields),
    { error: 'The first line names no field of this page set. Name the columns city, shops, streets.' });
  assert.deepEqual(rowsFromTable('city\n', fields), { error: 'Add at least one row under the first line.' });
  assert.deepEqual(rowsFromTable('  \n', fields), { error: 'Paste the rows with a first line that names the columns.' });
});

test('a page set reads as its rows and what was made', () => {
  assert.equal(pageSetFacts({ rows: 1, made: 0 }), '1 row · 0 made');
  assert.equal(pageSetFacts({ rows: 1200, made: 3 }), '1,200 rows · 3 made');
  assert.equal(fieldTags(fields), '{{city}} {{shops}} {{#each streets}}{{this}}{{/each}}');
  assert.deepEqual(rowCells({ values: { city: 'Leeds', shops: 12, streets: ['A', 'B'] } }, fields), ['Leeds', '12', 'A, B']);
  assert.equal(pageSetPath('p1', 's1'), 'projects/p1/content/page-sets/s1');
  assert.deepEqual(chunks([1, 2, 3, 4, 5], 2), [[1, 2], [3, 4], [5]]);
});
