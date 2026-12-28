export const pageFieldTypes = ['text', 'number', 'url', 'list'] as const;
export type PageFieldType = (typeof pageFieldTypes)[number];

export interface PageField {
  name: string;
  label: string;
  type: PageFieldType;
  required: boolean;
}

export type PageValue = string | number | string[];
export type PageValues = Record<string, PageValue>;

export const pageFieldNamePattern = /^[a-z][a-z0-9_]{0,39}$/;
export const pageFieldLimit = 20;
export const pageRowsPerRequest = 200;
export const pageHeadlineTemplateLength = 300;
export const pageMetaTemplateLength = 500;
const textValueLength = 2000;
const urlValueLength = 2048;
const listItemLimit = 50;
const listItemLength = 500;

type TemplateNode =
  | { kind: 'text'; text: string }
  | { kind: 'value'; name: string }
  | { kind: 'item' }
  | { kind: 'each'; name: string; body: TemplateNode[] }
  | { kind: 'if'; name: string; body: TemplateNode[] };

interface Block { kind: 'each' | 'if'; name: string; body: TemplateNode[]; line: number }

// A person reads this, so it names the template and the line where the problem is.
export class TemplateError extends Error {}

const tagPattern = /\{\{([^{}]*)\}\}/g;

function lineAt(template: string, position: number) {
  return template.slice(0, position).split('\n').length;
}

function fieldNamed(fields: PageField[], name: string) {
  return fields.find(field => field.name === name);
}

interface Parser {
  template: string;
  label: string;
  fields: PageField[];
  root: TemplateNode[];
  open: Block[];
}

function fail(parser: Parser, line: number, problem: string): never {
  throw new TemplateError(parser.label + ', line ' + line + ': ' + problem);
}

function current(parser: Parser) {
  const block = parser.open.at(-1);
  if (block) return block.body;
  return parser.root;
}

function insideEach(parser: Parser) {
  return parser.open.some(block => block.kind === 'each');
}

function openBlock(parser: Parser, kind: 'each' | 'if', name: string | undefined, line: number) {
  if (!name) fail(parser, line, '{{#' + kind + '}} needs the name of a field.');
  const field = fieldNamed(parser.fields, name);
  if (!field) fail(parser, line, '"' + name + '" is not a field of this page set.');
  if (kind === 'each' && field.type !== 'list') fail(parser, line, '{{#each}} needs a list field, and "' + name + '" is not one.');
  const block: Block = { kind, name, body: [], line };
  current(parser).push(block);
  parser.open.push(block);
}

function closeBlock(parser: Parser, kind: 'each' | 'if', line: number) {
  const block = parser.open.at(-1);
  if (!block || block.kind !== kind) fail(parser, line, '{{/' + kind + '}} closes nothing that is open.');
  parser.open.pop();
}

function addValue(parser: Parser, name: string, line: number) {
  if (name === 'this') {
    if (!insideEach(parser)) fail(parser, line, '{{this}} only works inside {{#each}}.');
    current(parser).push({ kind: 'item' });
    return;
  }
  if (!pageFieldNamePattern.test(name)) fail(parser, line, '"{{' + name + '}}" is not a field name.');
  if (!fieldNamed(parser.fields, name)) fail(parser, line, '"' + name + '" is not a field of this page set.');
  current(parser).push({ kind: 'value', name });
}

function blockKind(word: string) {
  if (word.endsWith('each')) return 'each';
  return 'if';
}

function addTag(parser: Parser, inner: string, line: number) {
  const [word = '', name, extra] = inner.trim().split(/\s+/);
  if (extra) fail(parser, line, '"{{' + inner.trim() + '}}" is not a tag Pinler knows.');
  if (word === '#each' || word === '#if') {
    openBlock(parser, blockKind(word), name, line);
    return;
  }
  if (word === '/each' || word === '/if') {
    closeBlock(parser, blockKind(word), line);
    return;
  }
  if (name) fail(parser, line, '"{{' + inner.trim() + '}}" is not a tag Pinler knows.');
  addValue(parser, word, line);
}

// Checks a template against the fields of its page set, so a set never saves a template it cannot render.
export function parseTemplate(template: string, fields: PageField[], label: string): TemplateNode[] {
  const parser: Parser = { template, label, fields, root: [], open: [] };
  let position = 0;
  for (const match of template.matchAll(tagPattern)) {
    const start = match.index;
    if (start > position) current(parser).push({ kind: 'text', text: template.slice(position, start) });
    addTag(parser, match[1]!, lineAt(template, start));
    position = start + match[0].length;
  }
  if (position < template.length) current(parser).push({ kind: 'text', text: template.slice(position) });
  const unclosed = parser.open.at(-1);
  if (unclosed) fail(parser, unclosed.line, '{{#' + unclosed.kind + ' ' + unclosed.name + '}} is never closed.');
  return parser.root;
}

function shown(value: PageValue | undefined) {
  if (value === undefined) return '';
  if (Array.isArray(value)) return value.join(', ');
  return String(value);
}

function present(value: PageValue | undefined) {
  if (value === undefined) return false;
  if (Array.isArray(value)) return value.length > 0;
  return String(value).length > 0;
}

function renderNodes(nodes: TemplateNode[], values: PageValues, item: string): string {
  let out = '';
  for (const node of nodes) {
    if (node.kind === 'text') out += node.text;
    if (node.kind === 'value') out += shown(values[node.name]);
    if (node.kind === 'item') out += item;
    if (node.kind === 'if' && present(values[node.name])) out += renderNodes(node.body, values, item);
    if (node.kind === 'each') {
      const entries = values[node.name];
      if (!Array.isArray(entries)) continue;
      for (const entry of entries) out += renderNodes(node.body, values, entry);
    }
  }
  return out;
}

export type ParsedTemplate = TemplateNode[];

export function renderTemplate(nodes: TemplateNode[], values: PageValues) {
  return renderNodes(nodes, values, '');
}

function textValue(value: unknown, limit: number) {
  if (typeof value !== 'string') return null;
  const trimmed = value.trim();
  if (!trimmed || trimmed.length > limit) return null;
  return trimmed;
}

function numberValue(value: unknown) {
  let number = Number.NaN;
  if (typeof value === 'number') number = value;
  if (typeof value === 'string' && value.trim()) number = Number(value.trim());
  if (!Number.isFinite(number)) return null;
  return number;
}

function urlValue(value: unknown) {
  const text = textValue(value, urlValueLength);
  if (!text || !URL.canParse(text)) return null;
  const url = new URL(text);
  const web = url.protocol === 'https:' || url.protocol === 'http:';
  if (!web) return null;
  return url.href;
}

function listValue(value: unknown) {
  if (!Array.isArray(value) || value.length > listItemLimit) return null;
  const items: string[] = [];
  for (const entry of value) {
    const item = textValue(entry, listItemLength);
    if (item === null) return null;
    items.push(item);
  }
  return items;
}

const typeHints: Record<PageFieldType, string> = {
  text: 'text of at most ' + textValueLength + ' characters',
  number: 'a number',
  url: 'a web address starting with https:// or http://',
  list: 'a list of at most ' + listItemLimit + ' texts',
};

function empty(value: unknown) {
  if (value === undefined || value === null) return true;
  if (typeof value === 'string') return value.trim() === '';
  if (Array.isArray(value)) return value.length === 0;
  return false;
}

function fieldValue(field: PageField, value: unknown): PageValue | null {
  if (field.type === 'number') return numberValue(value);
  if (field.type === 'url') return urlValue(value);
  if (field.type === 'list') return listValue(value);
  return textValue(value, textValueLength);
}

// The values of one row, checked against the fields. An empty value counts as missing.
export function rowValues(input: Record<string, unknown>, fields: PageField[]): { values: PageValues } | { reason: string } {
  for (const name of Object.keys(input)) {
    if (!fieldNamed(fields, name)) return { reason: '"' + name + '" is not a field of this page set.' };
  }
  const values: PageValues = {};
  for (const field of fields) {
    const given = input[field.name];
    if (empty(given)) {
      if (field.required) return { reason: 'It needs a value for "' + field.name + '".' };
      continue;
    }
    const value = fieldValue(field, given);
    if (value === null) return { reason: 'The value of "' + field.name + '" must be ' + typeHints[field.type] + '.' };
    values[field.name] = value;
  }
  return { values };
}
