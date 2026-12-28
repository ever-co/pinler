// SPDX-License-Identifier: Apache-2.0
// Page sets apart from their screen: the facts of a set, and the rows a person pastes from a spreadsheet.
import { inEnglish } from '@ever-pinler/runtime-strings';
import { text } from '../texts/texts.ts';

export const fieldTypes = ['text', 'number', 'url', 'list'] as const;
export type FieldType = (typeof fieldTypes)[number];

/** One column of the table behind a page set. */
export interface PageField {
  /** What the templates call it. */
  name: string;
  /** What a person calls it. */
  label: string;
  type: FieldType;
  required: boolean;
}

export type PageValue = string | number | readonly string[];

/** How many rows the server takes at once. */
export const rowsAtOnce = 200;

/** How many rows a page set holds. */
export const mostRows = 1000;

/** Stands between the entries of a list inside one cell. */
const entrySign = '|';

export const setFacts = ({ rows, made }: { rows: number; made: number }): string =>
  text('setFacts', { count: rows, rows: inEnglish.number(rows), made: inEnglish.number(made) });

const tagOf = ({ name, type }: PageField) => (type === 'list' ? `{{#each ${name}}}{{this}}{{/each}}` : `{{${name}}}`);

/** What a person copies into the templates, one tag for each field. */
export const fieldTags = (fields: readonly PageField[]): string => fields.map(tagOf).join(' ');

function cellText(value: PageValue | undefined): string {
  if (value === undefined) return '';
  if (typeof value === 'object') return value.join(', ');
  return String(value);
}

/** The values of a row in the order of the fields. A value of a field that is gone stays out. */
export const rowCells = (values: Readonly<Record<string, PageValue>>, fields: readonly PageField[]): string[] =>
  fields.map(({ name }) => cellText(values[name]));

// ---- Reading a pasted table

export interface TableRecord {
  /** The line of the pasted text it starts in, from 1. */
  line: number;
  cells: string[];
}

/** What stands in a cell, and where in the text the cell ends. */
interface Cell {
  value: string;
  end: number;
}

/** A spreadsheet copies cells apart by tabs. A file has commas. */
function separatorOf(pasted: string): string {
  const [firstLine = ''] = pasted.split('\n', 1);
  return firstLine.includes('\t') ? '\t' : ',';
}

function plainCell(pasted: string, start: number, separator: string): Cell {
  let end = start;
  while (end < pasted.length && pasted[end] !== separator && pasted[end] !== '\n') end += 1;
  return { value: pasted.slice(start, end).replaceAll('\r', ''), end };
}

/** What stands between two quotes, where a doubled quote is one of the text. Without its end it runs to the last sign. */
function quotedText(pasted: string, start: number): Cell {
  let value = '';
  let from = start;
  let quote = pasted.indexOf('"', from);
  while (quote >= 0) {
    value += pasted.slice(from, quote);
    if (pasted[quote + 1] !== '"') return { value, end: quote + 1 };
    value += '"';
    from = quote + 2;
    quote = pasted.indexOf('"', from);
  }
  return { value: value + pasted.slice(from), end: pasted.length };
}

function cellAt(pasted: string, start: number, separator: string): Cell {
  const plain = plainCell(pasted, start, separator);
  if (!plain.value.trimStart().startsWith('"')) return plain;
  const quoted = quotedText(pasted, pasted.indexOf('"', start) + 1);
  const rest = plainCell(pasted, quoted.end, separator);
  return { value: quoted.value + rest.value, end: rest.end };
}

const isFilled = (cell: string) => cell.trim() !== '';

/**
 * The records of a table as a spreadsheet copies it. A quoted cell may hold the separator, quotes and line breaks. Blank
 * lines are left out, and each record knows the line it started in.
 */
export function parseTable(pasted: string): TableRecord[] {
  const separator = separatorOf(pasted);
  const records: TableRecord[] = [];
  let record: TableRecord = { line: 1, cells: [] };
  let line = 1;
  let start = 0;
  while (start <= pasted.length) {
    const { value, end } = cellAt(pasted, start, separator);
    record.cells.push(value);
    line += pasted.slice(start, end).split('\n').length - 1;
    if (pasted[end] !== separator) {
      if (record.cells.some(isFilled)) records.push(record);
      line += 1;
      record = { line, cells: [] };
    }
    start = end + 1;
  }
  return records;
}

/** The values of one row, as the server takes them. */
export type RowValues = Record<string, string | string[]>;

export interface ReadRows {
  rows: RowValues[];
  /** The line each row started in, so a refused one can be named by it. */
  lines: number[];
  /** Columns that name no field of the set. */
  ignored: string[];
}

/** The field a column names. The name of a field comes before the label of another one. */
function fieldOf(heading: string, fields: readonly PageField[]): PageField | undefined {
  const wanted = heading.trim().toLowerCase();
  return fields.find(({ name }) => name === wanted) ?? fields.find(({ label }) => label.trim().toLowerCase() === wanted);
}

function valueOf(cell: string, { type }: PageField): string | string[] | undefined {
  const written = cell.trim();
  if (type !== 'list') return written || undefined;
  const entries = written.split(entrySign).map((entry) => entry.trim());
  const filled = entries.filter(Boolean);
  return filled.length > 0 ? filled : undefined;
}

function valuesOf(cells: readonly string[], columns: readonly (PageField | undefined)[]): RowValues {
  const values: RowValues = {};
  columns.forEach((field, at) => {
    if (!field) return;
    const value = valueOf(cells[at] ?? '', field);
    if (value !== undefined) values[field.name] = value;
  });
  return values;
}

/**
 * The rows of a pasted table whose first line names the columns, by the name or the label of a field. Without anything
 * to add it says what is missing.
 */
export function rowsFromTable(pasted: string, fields: readonly PageField[]): ReadRows | { problem: string } {
  const [heading, ...records] = parseTable(pasted);
  if (!heading) return { problem: text('noHeading') };
  const columns = heading.cells.map((cell) => fieldOf(cell, fields));
  if (!columns.some(Boolean)) return { problem: text('noField', { names: fields.map(({ name }) => name).join(', ') }) };
  if (records.length === 0) return { problem: text('noRow') };
  const unknown = heading.cells.filter((cell, at) => !columns[at] && isFilled(cell));
  return {
    rows: records.map(({ cells }) => valuesOf(cells, columns)),
    lines: records.map(({ line }) => line),
    ignored: unknown.map((cell) => cell.trim()),
  };
}
