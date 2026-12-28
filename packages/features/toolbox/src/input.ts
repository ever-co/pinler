// SPDX-License-Identifier: Apache-2.0
// The fields of a form made from what a tool, a job or a recipe takes: the catalog's JSON Schema, cut down to what a
// form can show. Pure, so the tests read it without drawing anything.
import type { FieldProblem } from '@ever-pinler/runtime-api-client';

/** How a value is written in the form. */
export type FieldKind = 'text' | 'number' | 'integer' | 'boolean' | 'choice' | 'lines' | 'json';

export interface InputField {
  name: string;
  kind: FieldKind;
  label: string;
  help?: string;
  required: boolean;
  /** For a choice: the values as the server takes them. */
  choices: readonly unknown[];
  /** The type of a text input: `email`, `url`, `date` or `text`. */
  inputType: string;
  min?: number;
  max?: number;
  placeholder?: string;
  /** What the form shows at first. */
  initial: string | boolean;
}

/** Names that belong together: one of the groups has to be given whole. */
export type Together = readonly (readonly string[])[];

interface SchemaField {
  type?: string;
  title?: string;
  description?: string;
  enum?: unknown[];
  default?: unknown;
  examples?: unknown[];
  minimum?: number;
  maximum?: number;
  format?: string;
  items?: SchemaField;
}

interface Schema {
  properties?: Record<string, SchemaField>;
  required?: string[];
  anyOf?: { required?: string[] }[];
}

const inputTypes: Record<string, string> = { email: 'email', uri: 'url', date: 'date' };

/** `fullName` as `Full name`, `page_url` as `Page url`. */
export function labelOfName(name: string): string {
  const words = name
    .replace(/([a-z0-9])([A-Z])/g, '$1 $2')
    .replace(/[_.-]+/g, ' ')
    .trim()
    .toLowerCase();
  return words.charAt(0).toUpperCase() + words.slice(1);
}

function kindOf(field: SchemaField): FieldKind {
  if (field.enum && field.enum.length > 0) return 'choice';
  if (field.type === 'number' || field.type === 'integer' || field.type === 'boolean') return field.type;
  if (field.type === 'array') {
    const itemType = field.items?.type;
    const isSimple = itemType === 'string' || itemType === 'number' || itemType === 'integer';
    return isSimple && !field.items?.enum ? 'lines' : 'json';
  }
  if (field.type === 'object') return 'json';
  return 'text';
}

function written(value: unknown, kind: FieldKind): string | boolean {
  if (kind === 'boolean') return value === true;
  if (value === undefined || value === null) return '';
  if (kind === 'lines' && Array.isArray(value)) return value.map(String).join('\n');
  if (kind === 'json') return JSON.stringify(value, null, 2);
  if (kind === 'choice') return JSON.stringify(value);
  return String(value);
}

/** The fields of a schema, in its order. A schema that is no object has none. */
export function fieldsOf(schema: unknown): InputField[] {
  const { properties = {}, required = [] } = (schema ?? {}) as Schema;
  return Object.entries(properties).map(([name, field]) => {
    const kind = kindOf(field);
    const example = field.examples?.[0];
    return {
      name,
      kind,
      label: field.title ?? labelOfName(name),
      help: field.description,
      required: required.includes(name),
      choices: field.enum ?? [],
      inputType: inputTypes[field.format ?? ''] ?? 'text',
      min: field.minimum,
      max: field.maximum,
      placeholder: example === undefined || kind === 'json' ? undefined : String(example),
      initial: written(field.default, kind),
    };
  });
}

/** The groups of names of which one has to be given whole, such as a full name or a first and a last name. */
export function togetherOf(schema: unknown): Together {
  const { anyOf = [] } = (schema ?? {}) as Schema;
  return anyOf.map((choice) => choice.required ?? []).filter((names) => names.length > 0);
}

type Read = { value: unknown } | { problem: 'number' | 'integer' | 'json' } | undefined;

function readOne(field: InputField, raw: FormDataEntryValue | null): Read {
  if (field.kind === 'boolean') return { value: raw !== null };
  const given = typeof raw === 'string' ? raw.trim() : '';
  if (given === '') return undefined;
  if (field.kind === 'number' || field.kind === 'integer') {
    const number = Number(given);
    if (!Number.isFinite(number)) return { problem: 'number' };
    if (field.kind === 'integer' && !Number.isInteger(number)) return { problem: 'integer' };
    return { value: number };
  }
  if (field.kind === 'choice') return { value: JSON.parse(given) as unknown };
  if (field.kind === 'lines') {
    const lines = given.split('\n').map((line) => line.trim()).filter(Boolean);
    return { value: lines };
  }
  if (field.kind === 'json') {
    try {
      return { value: JSON.parse(given) as unknown };
    } catch {
      return { problem: 'json' };
    }
  }
  return { value: given };
}

/** What a problem found here is called, so the screen puts it in its own words. */
export type LocalProblem = { path: string; kind: 'number' | 'integer' | 'json' };

/** The values of a form, by name, and what could not be read. An empty field is left out, so its default holds. */
export function valuesOf(fields: readonly InputField[], form: FormData): { values: Record<string, unknown>; problems: LocalProblem[] } {
  const values: Record<string, unknown> = {};
  const problems: LocalProblem[] = [];
  for (const field of fields) {
    const read = readOne(field, form.get(field.name));
    if (read === undefined) continue;
    if ('problem' in read) problems.push({ path: field.name, kind: read.problem });
    else values[field.name] = read.value;
  }
  return { values, problems };
}

/** The problem of one field among those the server named. Its paths are the names, or `input.<name>`. */
export function problemOf(problems: readonly FieldProblem[], name: string): string | undefined {
  const found = problems.find(({ path }) => path === name || path === `input.${name}` || path.startsWith(`${name}.`));
  return found?.message;
}

/** The values as the generated client types a free object of the API. */
export function asBody(values: Record<string, unknown>): Record<string, never> {
  return values as Record<string, never>;
}
