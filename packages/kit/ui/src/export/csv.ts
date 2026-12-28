// SPDX-License-Identifier: Apache-2.0
export type CsvCell = string | number | null | undefined;
export type CsvRow = readonly CsvCell[];

/** Spreadsheets read the accents of a file only when it starts with this mark. */
const byteOrderMark = '\uFEFF';
const lineEnd = '\r\n';

/** What a spreadsheet takes for a formula: one of these signs, also in full width and after blanks. */
const formulaStart = /^[\s\uFEFF]*[=+@\-＝＋＠－]/u;
const controlStart = /^[\t\r\n]/u;

function wouldRun(text: string): boolean {
  return formulaStart.test(text) || controlStart.test(text);
}

/** A leading quote keeps a text from running as a formula. Numbers stay as they are, negative ones too. */
function cellText(value: CsvCell): string {
  if (value === null || value === undefined) return '';
  if (typeof value === 'number') return String(value);
  if (wouldRun(value)) return `'${value}`;
  return value;
}

function quote(value: CsvCell): string {
  const text = cellText(value);
  return `"${text.replaceAll('"', '""')}"`;
}

/** The text of a file that spreadsheet programs open: every cell quoted, and no text able to run as a formula. */
export function toCsv(rows: readonly CsvRow[]): string {
  const lines = rows.map((row) => row.map(quote).join(','));
  return byteOrderMark + lines.join(lineEnd) + lineEnd;
}

/**
 * Rows as text a spreadsheet takes from the clipboard: cells apart by tabs, rows by line ends. A tab or a line end
 * inside a cell becomes a space, and a text that would run as a formula is kept from running.
 */
export function toTabs(rows: readonly CsvRow[]): string {
  const flat = (value: CsvCell) => cellText(value).replaceAll(/[\t\r\n]+/g, ' ');
  return rows.map((row) => row.map(flat).join('\t')).join(lineEnd);
}
