// SPDX-License-Identifier: Apache-2.0
import type { CsvRow } from './csv.ts';

/** The rows behind `table.golden.csv`, the file that the export of the old web app wrote for them. */
export const goldenRows: CsvRow[] = [
  ['run_id', 'label', 'value'],
  ['quotes', 'line, "one"\nwith éclair', -3],
  ['windows line end', 'first\r\nsecond', 'a;b'],
  ['details', '{"count":1}', '"'],
  ['empty', null, undefined],
  ['empty text', '', ' '],
  ['numbers', 0, 1250000],
  ['small numbers', -0.5, 1e-7],
  ['large numbers', 1e21, Number.MAX_SAFE_INTEGER],
  ['text that is a number', '-3', '3'],
  ['signs', '=1+1', '+49 30 000000'],
  ['more signs', '@example', '-'],
  ['full-width signs', '＝1+1', '＋1'],
  ['more full-width signs', '＠example', '－1'],
  ['blanks in front', '  +something', '\u00A0=1'],
  ['marks in front', '\uFEFF=1', '\u2003-1'],
  ['control characters in front', '\ttab', '\rreturn'],
  ['line end in front', '\nnext', '\n=next'],
  ['already marked', "'=1", "'"],
  ['a sign later on', 'a=1', '1-2'],
  ['writing systems', 'Füße, 東京, שלום', '🙂'],
  ['separators', '\u2028=1', 'one\u2029two'],
  [],
  ['one cell'],
];
