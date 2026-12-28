// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { toCsv, toTabs } from './csv.ts';
import { goldenRows } from './table.golden.ts';
import golden from './table.golden.csv?raw';

test('a file is the same text that the old web app wrote', () => {
  expect(golden.startsWith('\uFEFF"run_id"')).toBe(true);
  expect(golden).toContain('"windows line end","first\r\nsecond","a;b"\r\n');
  expect(toCsv(goldenRows)).toBe(golden);
});

test('quotes, accents, empty cells and numbers stay, and a text that looks like a formula cannot run', () => {
  const csv = toCsv([
    ['label', 'value', 'details_json'],
    ['line, "one"\nwith éclair', -3, '{"count":1}'],
    ['  +something', '=formula', ''],
    ['\ttab', null, undefined],
  ]);
  expect(csv.startsWith('\uFEFF"label"')).toBe(true);
  expect(csv).toContain('"line, ""one""\nwith éclair","-3"');
  expect(csv).toContain('"{""count"":1}"');
  expect(csv).toContain(`"'  +something","'=formula"`);
  expect(csv).toContain(`"'\ttab","",""`);
  expect(csv.endsWith('\r\n')).toBe(true);
});

test('rows for the clipboard keep one line per row and no formula', () => {
  const rows = [
    ['Page', 'Clicks'],
    ['/a\tb', 12],
    ['=1+1', null],
    ['two\nlines', -3],
  ];
  expect(toTabs(rows)).toBe("Page\tClicks\r\n/a b\t12\r\n'=1+1\t\r\ntwo lines\t-3");
});
