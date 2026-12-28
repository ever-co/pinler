import type { ArticleCheck, ArticleSummary } from './content';

export const pageFieldTypes = ['text', 'number', 'url', 'list'] as const;
export type PageFieldType = typeof pageFieldTypes[number];

export interface PageField {
  name: string;
  label: string;
  type: PageFieldType;
  required: boolean;
}

export type PageValue = string | number | string[];
export type PageValues = Record<string, PageValue>;

export interface PageSet {
  id: string;
  name: string;
  fields: PageField[];
  headlineTemplate: string;
  metaTemplate: string;
  bodyTemplate: string;
  rows: number;
  made: number;
  createdAt: string;
  updatedAt: string;
}

export type PageSetDraft = Pick<PageSet, 'name' | 'fields' | 'headlineTemplate' | 'metaTemplate' | 'bodyTemplate'>;

// A field sent without a label takes its name as label.
export type PageFieldInput = Omit<PageField, 'label'> & { label?: string };
export type PageSetInput = Omit<PageSetDraft, 'fields'> & { fields: PageFieldInput[] };

export interface PageRow {
  id: string;
  position: number;
  values: PageValues;
  articleId: string | null;
  createdAt: string;
}

export interface PageRowsResult {
  inserted: PageRow[];
  skipped: { index: number; reason: string }[];
  summary: { inserted: number; skipped: number };
}

export interface PagePreview {
  headline: string;
  slug: string | null;
  metaDescription: string;
  markdown: string;
  refusal: string | null;
  checks: ArticleCheck[];
}

export interface MakePagesResult {
  made: { rowId: string; article: ArticleSummary }[];
  skipped: { rowId: string; reason: string }[];
  summary: { made: number; skipped: number; remaining: number };
}

// What the API takes in one request.
export const pageRowsPerRequest = 200;
export const pageRowLimit = 1000;
const listSeparator = '|';

export function pageSetsPath(projectId: string) {
  return 'projects/' + projectId + '/content/page-sets';
}

export function pageSetPath(projectId: string, setId: string) {
  return pageSetsPath(projectId) + '/' + setId;
}

export function pageSetFacts(set: Pick<PageSet, 'rows' | 'made'>) {
  const rows = new Intl.NumberFormat('en-US').format(set.rows);
  const made = new Intl.NumberFormat('en-US').format(set.made);
  let rowWord = 'rows';
  if (set.rows === 1) rowWord = 'row';
  return rows + ' ' + rowWord + ' · ' + made + ' made';
}

function fieldTag(field: PageField) {
  if (field.type === 'list') return '{{#each ' + field.name + '}}{{this}}{{/each}}';
  return '{{' + field.name + '}}';
}

// The tags a person can copy into the templates, one per field.
export function fieldTags(fields: PageField[]) {
  return fields.map(fieldTag).join(' ');
}

function valueText(value: PageValue | undefined) {
  if (value === undefined) return '';
  if (Array.isArray(value)) return value.join(', ');
  return String(value);
}

export function rowCells(row: Pick<PageRow, 'values'>, fields: PageField[]) {
  return fields.map(field => valueText(row.values[field.name]));
}

export interface TableRecord {
  line: number;
  cells: string[];
}

function separatorOf(text: string) {
  const firstLine = text.split(/\r?\n/, 1)[0];
  if (firstLine.includes('\t')) return '\t';
  return ',';
}

// Comma or tab separated text, as a spreadsheet copies it: quoted cells may hold the separator, quotes and line breaks.
export function parseTable(text: string): TableRecord[] {
  const separator = separatorOf(text);
  const records: TableRecord[] = [];
  let cells: string[] = [];
  let cell = '';
  let quoted = false;
  let line = 1;
  let recordLine = 1;
  const endRecord = () => {
    cells.push(cell);
    const blank = cells.every(value => value.trim() === '');
    if (!blank) records.push({ line: recordLine, cells });
    cells = [];
    cell = '';
  };
  for (let index = 0; index < text.length; index++) {
    const char = text[index];
    if (quoted) {
      const escapedQuote = char === '"' && text[index + 1] === '"';
      if (escapedQuote) {
        cell += '"';
        index++;
      } else if (char === '"') {
        quoted = false;
      } else {
        if (char === '\n') line++;
        cell += char;
      }
      continue;
    }
    if (char === '"' && cell.trim() === '') {
      cell = '';
      quoted = true;
    } else if (char === separator) {
      cells.push(cell);
      cell = '';
    } else if (char === '\n') {
      endRecord();
      line++;
      recordLine = line;
    } else if (char !== '\r') {
      cell += char;
    }
  }
  endRecord();
  return records;
}

export type TableRow = Record<string, string | string[]>;

export interface TableRows {
  rows: TableRow[];
  lines: number[];
  ignored: string[];
}

function fieldFor(header: string, fields: PageField[]) {
  const wanted = header.trim().toLowerCase();
  return fields.find(field => field.name === wanted || field.label.trim().toLowerCase() === wanted);
}

function cellValue(cell: string, field: PageField): string | string[] | null {
  const text = cell.trim();
  if (!text) return null;
  if (field.type !== 'list') return text;
  const items = text.split(listSeparator).map(item => item.trim()).filter(Boolean);
  if (!items.length) return null;
  return items;
}

// Rows of values from pasted text whose first line names the columns, by field name or label.
// A list field takes its items separated by |. Columns that name no field are left out and reported.
export function rowsFromTable(text: string, fields: PageField[]): TableRows | { error: string } {
  const [header, ...records] = parseTable(text);
  if (!header) return { error: 'Paste the rows with a first line that names the columns.' };
  const columns = header.cells.map(cell => fieldFor(cell, fields));
  if (!columns.some(Boolean)) {
    const names = fields.map(field => field.name).join(', ');
    return { error: 'The first line names no field of this page set. Name the columns ' + names + '.' };
  }
  const ignored = header.cells
    .filter((cell, index) => !columns[index] && cell.trim() !== '')
    .map(cell => cell.trim());
  if (!records.length) return { error: 'Add at least one row under the first line.' };
  const rows = records.map(record => {
    const row: TableRow = {};
    columns.forEach((field, index) => {
      if (!field) return;
      const value = cellValue(record.cells[index] ?? '', field);
      if (value !== null) row[field.name] = value;
    });
    return row;
  });
  return { rows, lines: records.map(record => record.line), ignored };
}

export function chunks<T>(items: T[], size: number) {
  const parts: T[][] = [];
  for (let start = 0; start < items.length; start += size) parts.push(items.slice(start, start + size));
  return parts;
}
