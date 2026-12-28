// SPDX-License-Identifier: Apache-2.0
// Makes inputs for a tool from the schema it advertises: good ones that use everything the schema allows, and for each
// rule one that breaks only that rule. The same schema always gives the same input.
import { createHash } from 'node:crypto';

// For texts with a pattern. The first one that fits is taken.
const patterned = ['US', 'en', 'en-US', 'first-entry', 'first_entry', 'first.entry', 'a1'.repeat(32), 'pinv_' + 'A1b2C3d4_-'.repeat(4) + 'xyz',
  'https://github.com/example/first-entry', 'github', 'registry:first-entry', 'github:example/first-entry'];
const formatted = { uri: 'https://example.com/page?a=1', email: 'person@example.com', date: '2026-11-02', 'date-time': '2026-11-02T09:30:00+01:00' };
const recordKeys = ['property', 'region'];

const isNull = (schema) => schema.type === 'null';
const isObject = (value) => typeof value === 'object' && value !== null && !Array.isArray(value);

export const alternatives = (schema) => (schema.anyOf ?? schema.oneOf ?? []).filter((option) => !isNull(option));
export const allowsNull = (schema) => (schema.anyOf ?? schema.oneOf ?? []).some(isNull);

function uuidFor(place) {
  const hash = createHash('sha256').update(place).digest('hex');
  return [hash.slice(0, 8), hash.slice(8, 12), '4' + hash.slice(13, 16), '8' + hash.slice(17, 20), hash.slice(20, 32)].join('-');
}

function fits(text, schema) {
  return new RegExp(schema.pattern, 'u').test(text) && text.length >= (schema.minLength ?? 0) && text.length <= (schema.maxLength ?? Infinity);
}

// A free text has spaces around it, to show whether the tool trims, and signs that are written differently in an address.
function freeText(schema, name) {
  const longest = schema.maxLength ?? Infinity;
  let text = ' ' + name + ' & ä ';
  if (text.length > longest) text = 'a'.repeat(Math.min(longest, 2));
  return text.padEnd(schema.minLength ?? 0, 'a');
}

function textFor(schema, place) {
  if (schema.format === 'uuid') return uuidFor(place);
  if (formatted[schema.format]) return formatted[schema.format];
  if (!schema.pattern) return freeText(schema, place.split('.').at(-1).replace(/\[\d+\]/g, ''));
  const found = patterned.find((text) => fits(text, schema));
  if (found === undefined) throw new Error('No example fits ' + schema.pattern + ' at ' + place + '.');
  return found;
}

function numberFor(schema) {
  const least = Math.max(schema.minimum ?? 0, (schema.exclusiveMinimum ?? -1) + 1);
  const middle = schema.type === 'number' ? least + 1.5 : least + 1;
  return Math.min(middle, schema.maximum ?? Infinity);
}

function listFor(schema, place, way) {
  const wanted = way.everything ? Math.max(2, schema.minItems ?? 0) : (schema.minItems ?? 0);
  const length = Math.min(wanted, schema.maxItems ?? Infinity);
  return Array.from({ length }, (_, index) => sample(schema.items ?? {}, place + '[' + index + ']', way));
}

function objectFor(schema, place, way) {
  const required = new Set(schema.required ?? []);
  const members = Object.entries(schema.properties ?? {}).filter(([name]) => way.everything || required.has(name));
  const entries = members.map(([name, member]) => [name, sample(member, place + '.' + name, way)]);
  if (way.everything && isObject(schema.additionalProperties)) {
    entries.push(...recordKeys.map((name) => [name, sample(schema.additionalProperties, place + '.' + name, way)]));
  }
  if (way.unknownMember && schema.additionalProperties === undefined) entries.push(['not_known', 'x']);
  return Object.fromEntries(entries);
}

/**
 * A good value for a schema.
 * `way.everything`: every optional member too. `way.option`: which of several shapes. `way.empty`: nothing where the
 * schema allows nothing. `way.unknownMember`: one more member in every object whose schema does not speak of others.
 */
export function sample(schema, place, way) {
  if (way.empty && allowsNull(schema)) return null;
  const options = alternatives(schema);
  if (options.length > 0) return sample(options[Math.min(way.option ?? 0, options.length - 1)], place, way);
  if (schema.const !== undefined) return schema.const;
  if (schema.enum) return schema.enum[0];
  if (schema.type === 'string') return textFor(schema, place);
  if (schema.type === 'integer' || schema.type === 'number') return numberFor(schema);
  if (schema.type === 'boolean') return true;
  if (schema.type === 'array') return listFor(schema, place, way);
  if (schema.type === 'object') return objectFor(schema, place, way);
  return { any: [1.5, 'text', null] };
}

function nodes(schema, path, found) {
  const options = alternatives(schema);
  if (options.length > 0) {
    if (options.length === 1) nodes(options[0], path, found);
    else found.push({ path, schema });
    return found;
  }
  found.push({ path, schema });
  for (const [name, member] of Object.entries(schema.properties ?? {})) nodes(member, [...path, name], found);
  if (isObject(schema.additionalProperties)) nodes(schema.additionalProperties, [...path, recordKeys[0]], found);
  if (isObject(schema.items)) nodes(schema.items, [...path, 0], found);
  return found;
}

const otherType = { string: 7, integer: 'x', number: 'x', boolean: 'x', array: 'x', object: 'x' };

function wrongValues(schema) {
  const wrong = [];
  const add = (rule, value) => wrong.push({ rule, value });
  if (alternatives(schema).length > 0) return [{ rule: 'shape', value: true }];
  if (schema.const !== undefined) return [{ rule: 'const', value: 'nonsense' }];
  if (schema.enum) return [{ rule: 'enum', value: 'nonsense' }];
  if (otherType[schema.type] !== undefined) add('type', otherType[schema.type]);
  if (schema.type === 'integer') add('whole', numberFor(schema) + 0.5);
  if (schema.minimum > Number.MIN_SAFE_INTEGER) add('minimum', schema.minimum - 1);
  if (schema.exclusiveMinimum !== undefined) add('exclusiveMinimum', schema.exclusiveMinimum);
  if (schema.maximum < Number.MAX_SAFE_INTEGER) add('maximum', schema.maximum + 1);
  if (schema.format) add('format', 'nonsense');
  else if (schema.pattern) add('pattern', '~ ~');
  if (schema.minLength > 0) add('minLength', '');
  if (schema.maxLength !== undefined) add('maxLength', 'a'.repeat(schema.maxLength + 1));
  if (schema.minItems > 0) add('minItems', []);
  return wrong;
}

function changed(input, path, change) {
  const copy = structuredClone(input);
  const holder = path.slice(0, -1).reduce((value, step) => value[step], copy);
  change(holder, path.at(-1));
  return copy;
}

const valueAt = (input, path) => path.reduce((value, step) => value?.[step], input);

/** One broken input for each rule of a schema, each with the rule, the place and the part of the schema it breaks. */
export function brokenInputs(schema, input) {
  const broken = [];
  for (const node of nodes(schema, [], [])) {
    const value = valueAt(input, node.path);
    if (value === undefined) continue;
    const add = (rule, path, change) => broken.push({ rule, path, schema: node.schema, input: changed(input, path, change) });
    if (node.path.length > 0) {
      for (const { rule, value: wrong } of wrongValues(node.schema)) add(rule, node.path, (holder, key) => { holder[key] = wrong; });
    }
    for (const name of node.schema.required ?? []) add('required', [...node.path, name], (holder, key) => { delete holder[key]; });
    if (node.schema.additionalProperties === false) add('closed', [...node.path, 'not_known'], (holder, key) => { holder[key] = 'x'; });
    if (Array.isArray(value) && value.length > 0) {
      add('twice', node.path, (holder, key) => { holder[key] = [value[0], value[0]]; });
      if (node.schema.maxItems < 1000) {
        add('maxItems', node.path, (holder, key) => { holder[key] = Array(node.schema.maxItems + 1).fill(value[0]); });
      }
    }
  }
  return broken;
}

/** Whether a schema has a part for which `test` holds, looked at from the outside in. */
export function someNode(schema, test) {
  if (test(schema)) return true;
  const inner = [...(schema.anyOf ?? schema.oneOf ?? []), ...Object.values(schema.properties ?? {}), schema.items, schema.additionalProperties];
  return inner.filter(isObject).some((part) => someNode(part, test));
}
