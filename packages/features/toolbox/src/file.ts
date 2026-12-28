// SPDX-License-Identifier: Apache-2.0
import { type CsvCell, toCsv } from '@ever-pinler/kit-ui';

export type Row = Record<string, unknown>;

const isRow = (value: unknown): value is Row => typeof value === 'object' && value !== null && !Array.isArray(value);

/** The rows of a result: a list of them, or one result as a single row. Anything else has none. */
export function rowsOf(result: unknown): Row[] | undefined {
  if (Array.isArray(result)) return result.length > 0 && result.every(isRow) ? result : undefined;
  if (isRow(result)) return [result];
  return undefined;
}

function cellOf(value: unknown): CsvCell {
  if (value === null || value === undefined) return null;
  if (typeof value === 'string' || typeof value === 'number') return value;
  return JSON.stringify(value);
}

/** The rows as a spreadsheet file: a line of names, every name any row has, then a line for each row. */
export function csvOf(rows: readonly Row[]): string {
  const names = [...new Set(rows.flatMap((row) => Object.keys(row)))];
  return toCsv([names, ...rows.map((row) => names.map((name) => cellOf(row[name])))]);
}

/** The result as the JSON file the server would send: laid out with two spaces. */
export function jsonOf(result: unknown): string {
  return JSON.stringify(result, null, 2);
}
