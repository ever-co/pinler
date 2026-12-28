// SPDX-License-Identifier: Apache-2.0
import { beforeAll, expect, test } from 'vitest';
import { contentTexts } from '../texts/texts.ts';
import { fieldTags, type PageField, parseTable, rowCells, rowsFromTable, setFacts } from './page-sets.ts';

beforeAll(() => contentTexts.load());

const fields: PageField[] = [
  { name: 'city', label: 'City', type: 'text', required: true },
  { name: 'shops', label: 'Barber shops', type: 'number', required: false },
  { name: 'streets', label: 'streets', type: 'list', required: false },
];

test('pasted comma separated text keeps quoted separators, quotes and line breaks', () => {
  const pasted = 'city,note\r\n"Leeds, West Yorkshire","He said ""yes"""\r\n\r\nYork,"two\nlines"\n';
  expect(parseTable(pasted)).toEqual([
    { line: 1, cells: ['city', 'note'] },
    { line: 2, cells: ['Leeds, West Yorkshire', 'He said "yes"'] },
    { line: 4, cells: ['York', 'two\nlines'] },
  ]);
});

test('text copied from a spreadsheet is split on tabs', () => {
  expect(parseTable('City\tShops\nHull, East\t4')).toEqual([
    { line: 1, cells: ['City', 'Shops'] },
    { line: 2, cells: ['Hull, East', '4'] },
  ]);
});

test('a row after a cell with line breaks is named by its own line', () => {
  const pasted = 'city,note\nYork,"one\ntwo\n\nthree"\nBath,\n\nHull,last';
  expect(parseTable(pasted).map(({ line, cells }) => [line, cells[0]])).toEqual([
    [1, 'city'],
    [2, 'York'],
    [6, 'Bath'],
    [8, 'Hull'],
  ]);
});

test('empty cells keep their place, and a quote inside a word is a sign like others', () => {
  expect(parseTable('a\tb\tc\n\t\tlast\n "x"\t5" pipe\t""')).toEqual([
    { line: 1, cells: ['a', 'b', 'c'] },
    { line: 2, cells: ['', '', 'last'] },
    { line: 3, cells: ['x', '5" pipe', ''] },
  ]);
  expect(parseTable('city\n"Leeds" North')[1]).toEqual({ line: 2, cells: ['Leeds North'] });
});

test('a quote that is never closed takes the rest of the text', () => {
  expect(parseTable('city,note\nYork,"open, and\non')).toEqual([
    { line: 1, cells: ['city', 'note'] },
    { line: 2, cells: ['York', 'open, and\non'] },
  ]);
});

test('columns match fields by name or label, lists split on a bar, empty cells stay out', () => {
  const pasted = 'CITY,Barber shops,streets,county\nLeeds,12,Briggate | Call Lane,West Yorkshire\nBath,,,\n';
  expect(rowsFromTable(pasted, fields)).toEqual({
    rows: [{ city: 'Leeds', shops: '12', streets: ['Briggate', 'Call Lane'] }, { city: 'Bath' }],
    lines: [2, 3],
    ignored: ['county'],
  });
});

test('a column goes to the field of that name before one with that label', () => {
  const crossed: PageField[] = [
    { name: 'town', label: 'city', type: 'text', required: true },
    { name: 'city', label: 'Region', type: 'text', required: false },
  ];
  expect(rowsFromTable('city,town\nLeeds,Otley', crossed)).toMatchObject({ rows: [{ city: 'Leeds', town: 'Otley' }] });
});

test('a list of bars alone is an empty cell, and a row without any value is still a row', () => {
  expect(rowsFromTable('city,streets,county\nYork, | |,North\n,,South', fields)).toMatchObject({ rows: [{ city: 'York' }, {}], lines: [2, 3] });
});

test('pasted text that names no field, or has no row, is refused with what to do', () => {
  expect(rowsFromTable('town,county\nLeeds,West', fields)).toEqual({
    problem: 'The first line names no field of this page set. Name the columns city, shops, streets.',
  });
  expect(rowsFromTable('city\n', fields)).toEqual({ problem: 'Add at least one row under the first line.' });
  expect(rowsFromTable('  \n', fields)).toEqual({ problem: 'Paste the rows with a first line that names the columns.' });
  expect(rowsFromTable('', fields)).toEqual({ problem: 'Paste the rows with a first line that names the columns.' });
});

test('a page set reads as its rows and what was made', () => {
  expect(setFacts({ rows: 1, made: 0 })).toBe('1 row · 0 made');
  expect(setFacts({ rows: 1200, made: 3 })).toBe('1,200 rows · 3 made');
  expect(fieldTags(fields)).toBe('{{city}} {{shops}} {{#each streets}}{{this}}{{/each}}');
  expect(rowCells({ city: 'Leeds', shops: 12, streets: ['A', 'B'] }, fields)).toEqual(['Leeds', '12', 'A, B']);
  expect(rowCells({ shops: 0, county: 'gone' }, fields)).toEqual(['', '0', '']);
});

test('a thousand rows are read at once', () => {
  const lines = Array.from({ length: 1000 }, (_line, at) => `"City ${at}, North",${at},"Main ""${at}""|Side"`);
  const read = rowsFromTable(`city,shops,streets\n${lines.join('\n')}`, fields);
  expect(read).toMatchObject({ ignored: [] });
  if ('problem' in read) throw new Error(read.problem);
  expect(read.rows).toHaveLength(1000);
  expect(read.lines.at(-1)).toBe(1001);
  expect(read.rows.at(-1)).toEqual({ city: 'City 999, North', shops: '999', streets: ['Main "999"', 'Side'] });
});
