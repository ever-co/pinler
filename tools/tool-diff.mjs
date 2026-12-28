// SPDX-License-Identifier: Apache-2.0
// Compares two schemas of a tool input: what a caller may send, whatever way it is written down.
//   node tools/tool-diff.mjs <recorded entry or schema> <other entry or schema>
import { readFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';

// Words that say nothing about what a caller may send. An `x-` word belongs to the document that carries the schema.
const silent = new Set(['$schema', '$id', '$defs', 'definitions', 'title', '$comment', 'examples']);
const isSilent = (name) => silent.has(name) || name.startsWith('x-');
// A format that brings its own rule. The pattern beside it is how one library writes that rule.
const ownRule = new Set(['uuid', 'email', 'date', 'date-time', 'uri']);
const safeWhole = 2 ** 53 - 1;
const wholeFormats = { int8: [-(2 ** 7), 2 ** 7 - 1], int16: [-(2 ** 15), 2 ** 15 - 1], int32: [-(2 ** 31), 2 ** 31 - 1], uint8: [0, 2 ** 8 - 1],
  uint16: [0, 2 ** 16 - 1], uint32: [0, 2 ** 32 - 1], int64: [-safeWhole, safeWhole], uint64: [0, safeWhole], int: [-safeWhole, safeWhole], uint: [0, safeWhole] };
const otherNumbers = new Set(['double', 'float']);

const isObject = (value) => typeof value === 'object' && value !== null && !Array.isArray(value);
const isNull = (schema) => schema.type === 'null' || schema.const === null;

function resolved(schema, root) {
  if (!schema.$ref) return schema;
  const target = schema.$ref.replace(/^#\//, '').split('/').reduce((value, step) => value?.[step], root);
  if (!target) throw new Error('Nothing stands at ' + schema.$ref + '.');
  const { $ref, ...beside } = schema;
  return { ...resolved(target, root), ...beside };
}

// Three ways to write "one of these words", and three to write "or nothing", become one.
function oneSpelling(schema) {
  const { anyOf, oneOf, ...rest } = schema;
  const types = Array.isArray(rest.type) ? rest.type : undefined;
  const options = anyOf ?? oneOf ?? types?.map((type) => ({ ...rest, type }));
  if (!options) return { base: rest, options: [], nullable: false };
  const base = types ? { description: rest.description } : rest;
  const real = options.filter((option) => !isNull(option));
  const nullable = real.length < options.length;
  const words = real.map((option) => option.const);
  if (real.length > 1 && words.every((word) => typeof word === 'string')) return { base: { ...base, type: 'string', enum: words }, options: [], nullable };
  if (real.length === 1) return { base: { ...base, ...real[0], description: base.description ?? real[0].description }, options: [], nullable };
  return { base, options: real, nullable };
}

function limits(schema) {
  if (schema.type !== 'integer' && schema.type !== 'number') return {};
  const [least, most] = wholeFormats[schema.format] ?? [];
  const isWhole = schema.type === 'integer';
  let minimum = schema.minimum ?? least;
  let maximum = schema.maximum ?? most;
  if (isWhole && schema.exclusiveMinimum !== undefined) minimum = schema.exclusiveMinimum + 1;
  if (isWhole && schema.exclusiveMaximum !== undefined) maximum = schema.exclusiveMaximum - 1;
  const found = { minimum, maximum };
  if (minimum <= -safeWhole) found.minimum = undefined;
  if (maximum >= safeWhole) found.maximum = undefined;
  if (!isWhole) Object.assign(found, { exclusiveMinimum: schema.exclusiveMinimum, exclusiveMaximum: schema.exclusiveMaximum });
  return found;
}

const defined = (value) => Object.fromEntries(Object.entries(value).filter(([, member]) => member !== undefined));

/** A schema in one spelling: without references, libraries' habits and words that say nothing. */
export function normalForm(schema, root = schema) {
  if (!isObject(schema)) return schema;
  const { base, options, nullable } = oneSpelling(resolved(schema, root));
  // The only option may be a reference, or be written in several ways itself.
  if (base.$ref || base.anyOf || base.oneOf || Array.isArray(base.type)) {
    const inner = normalForm(base, root);
    return defined({ ...inner, nullable: nullable || inner.nullable || undefined });
  }
  const normal = {};
  for (const [name, value] of Object.entries(base)) {
    if (!isSilent(name)) normal[name] = value;
  }
  if (normal.const !== undefined) {
    normal.enum = [normal.const];
    delete normal.const;
  }
  if (normal.enum && normal.type === undefined) normal.type = typeof normal.enum[0];
  Object.assign(normal, { exclusiveMinimum: undefined, exclusiveMaximum: undefined }, limits(normal));
  if (wholeFormats[normal.format] || otherNumbers.has(normal.format)) delete normal.format;
  if (ownRule.has(normal.format)) delete normal.pattern;
  if (normal.minLength === 0) delete normal.minLength;
  if (normal.minItems === 0) delete normal.minItems;
  if (normal.properties) {
    normal.properties = Object.fromEntries(Object.entries(normal.properties).map(([name, member]) => [name, normalForm(member, root)]));
  }
  if (normal.required) normal.required = normal.required.length > 0 ? normal.required.toSorted() : undefined;
  if (normal.items) normal.items = normalForm(normal.items, root);
  if (isObject(normal.additionalProperties)) normal.additionalProperties = normalForm(normal.additionalProperties, root);
  const isOpen = normal.additionalProperties === true || (isObject(normal.additionalProperties) && Object.keys(normal.additionalProperties).length === 0);
  if (isOpen) delete normal.additionalProperties;
  if (normal.propertyNames) normal.propertyNames = normalForm(normal.propertyNames, root);
  if (normal.propertyNames && JSON.stringify(normal.propertyNames) === '{"type":"string"}') delete normal.propertyNames;
  if (options.length > 0) normal.anyOf = options.map((option) => normalForm(option, root));
  if (nullable) normal.nullable = true;
  return defined(normal);
}

const same = (left, right) => JSON.stringify(left) === JSON.stringify(right);
// The place of the whole input. A member whose name holds a sign of the paths is written in quotes, so no member has it.
export const wholeInput = '(input)';

function stepOf(name) {
  const holdsSigns = /[.[\]()*"]/.test(name);
  if (holdsSigns) return JSON.stringify(name);
  return name;
}

const inside = ['items', 'additionalProperties', 'propertyNames'];

function compare(left, right, path, found) {
  const add = (rule, was, is) => found.push(defined({ path: path || wholeInput, rule, was, is }));
  const names = new Set([...Object.keys(left), ...Object.keys(right)]);
  names.delete('properties');
  names.delete('anyOf');
  for (const name of names) {
    const both = inside.includes(name) && isObject(left[name]) && isObject(right[name]);
    const step = name === 'items' ? path + '[]' : path + '.*';
    if (both) compare(left[name], right[name], step, found);
    else if (name === 'enum' && left.enum && right.enum) {
      if (!same(left.enum.toSorted(), right.enum.toSorted())) add('enum', left.enum, right.enum);
    } else if (!same(left[name], right[name])) add(name, left[name], right[name]);
  }
  const members = new Set([...Object.keys(left.properties ?? {}), ...Object.keys(right.properties ?? {})]);
  for (const name of members) {
    const inner = path === '' ? stepOf(name) : path + '.' + stepOf(name);
    const [was, is] = [left.properties?.[name], right.properties?.[name]];
    if (was && is) compare(was, is, inner, found);
    else found.push(defined({ path: inner, rule: 'name', was: was && 'there', is: is && 'there' }));
  }
  const [shapes, others] = [left.anyOf ?? [], right.anyOf ?? []];
  if (shapes.length !== others.length) add('shapes', shapes.length, others.length);
  else shapes.forEach((shape, index) => compare(shape, others[index], path + '(' + (index + 1) + ')', found));
  return found;
}

/** Every difference in what two schemas allow or say, each with its place, the rule and both values. */
export const differences = (recorded, other) => compare(normalForm(recorded), normalForm(other), '', []);

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [recorded, other] = await Promise.all(process.argv.slice(2, 4).map(async (file) => JSON.parse(await readFile(file, 'utf8'))));
  if (!other) throw new Error('Name two files.');
  const found = differences(recorded.inputSchema ?? recorded, other.inputSchema ?? other);
  for (const { path, rule, was, is } of found) console.info(path + ', ' + rule + ': ' + JSON.stringify(was) + ' -> ' + JSON.stringify(is));
  console.info(found.length === 0 ? 'No difference.' : found.length + ' differences.');
  process.exitCode = found.length === 0 ? 0 : 1;
}
