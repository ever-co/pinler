// SPDX-License-Identifier: Apache-2.0
// Compares two schemas by what they allow. One document is written by hand and the other is made from types, so the same
// rule is written in different ways: a value that can be null, a part that is named elsewhere, a single listed value.
import { resolve } from '../api-document.mjs';

const limits = ['minimum', 'maximum', 'exclusiveMinimum', 'exclusiveMaximum', 'multipleOf', 'minLength', 'maxLength', 'pattern',
  'minItems', 'maxItems', 'uniqueItems', 'minProperties', 'maxProperties', 'format', 'default'];
// How wide a number is in the memory of a server says nothing to a client.
const widths = new Set(['int8', 'int16', 'int32', 'int64', 'uint8', 'uint16', 'uint32', 'uint64', 'float', 'double']);

const isObject = (value) => value !== null && typeof value === 'object' && !Array.isArray(value);
const show = (value) => JSON.stringify(value);

function typeOfValue(value) {
  if (value === null) return 'null';
  return Number.isInteger(value) ? 'integer' : typeof value;
}

function empty() {
  return { types: new Set(), values: undefined, rules: {}, fields: new Map(), others: undefined, items: undefined, forms: [] };
}

// Both have to hold, as the parts of `allOf` do.
function both(one, other) {
  const fields = new Map(one.fields);
  for (const [name, { shape, isRequired }] of other.fields) {
    const known = fields.get(name);
    if (!known) fields.set(name, { shape, isRequired });
    else fields.set(name, { shape: both(known.shape, shape), isRequired: known.isRequired || isRequired });
  }
  const canBeNull = (one.types.has('null') || !one.types.size) && (other.types.has('null') || !other.types.size);
  const types = new Set([...one.types, ...other.types]);
  if (!canBeNull) types.delete('null');
  return {
    types,
    values: one.values ?? other.values,
    rules: { ...one.rules, ...other.rules },
    fields,
    others: one.others ?? other.others,
    items: one.items ?? other.items,
    forms: [...one.forms, ...other.forms],
  };
}

function ownShape(schema, document, trail) {
  const shape = empty();
  const required = new Set(schema.required ?? []);
  if (schema.type) shape.types = new Set([schema.type].flat());
  if (schema.enum) shape.values = schema.enum;
  if (schema.const !== undefined) shape.values = [schema.const];
  if (shape.values && !shape.types.size) shape.types = new Set(shape.values.map(typeOfValue));
  if (shape.values) shape.values = shape.values.filter((value) => value !== null);
  for (const limit of limits) if (schema[limit] !== undefined) shape.rules[limit] = schema[limit];
  if (widths.has(schema.format)) delete shape.rules.format;
  for (const [name, field] of Object.entries(schema.properties ?? {})) {
    shape.fields.set(name, { shape: shapeOf(field, document, trail), isRequired: required.has(name) });
  }
  for (const name of required) if (!shape.fields.has(name)) shape.fields.set(name, { shape: empty(), isRequired: true });
  if (schema.items) shape.items = shapeOf(schema.items, document, trail);
  const { additionalProperties } = schema;
  shape.others = isObject(additionalProperties) ? shapeOf(additionalProperties, document, trail) : additionalProperties;
  return shape;
}

// `trail` holds the named schemas on the way here. One that holds itself is looked at once.
export function shapeOf(schema, document, trail = []) {
  if (!isObject(schema)) return empty();
  const { $ref: reference } = schema;
  let shape = ownShape(schema, document, trail);
  if (reference && !trail.includes(reference)) {
    shape = both(shape, shapeOf(resolve(document, { $ref: reference }), document, [...trail, reference]));
  }
  for (const part of schema.allOf ?? []) shape = both(shape, shapeOf(part, document, trail));
  for (const forms of [schema.oneOf, schema.anyOf]) {
    if (!Array.isArray(forms)) continue;
    const shapes = forms.map((form) => shapeOf(form, document, trail));
    const isOnlyNull = ({ types }) => types.size === 1 && types.has('null');
    const real = shapes.filter((form) => !isOnlyNull(form));
    if (real.length === 1) shape = both(shape, real[0]);
    else shape.forms.push(...real);
    if (real.length < shapes.length) shape.types.add('null');
  }
  return shape;
}

const named = (types) => [...types].sort().join(' or ') || 'anything';

function typeDifferences(old, now) {
  // A form without a type of its own says it in its parts.
  if (!old.types.size || named(old.types) === named(now.types)) return [];
  return ['is ' + named(now.types) + ' instead of ' + named(old.types)];
}

function valueDifferences(old, now) {
  if (!old.values && !now.values) return [];
  if (!now.values) return ['takes any value instead of ' + old.values.map(show).join(', ')];
  if (!old.values) return ['is limited to ' + now.values.map(show).join(', ')];
  const lost = old.values.filter((value) => !now.values.includes(value));
  const added = now.values.filter((value) => !old.values.includes(value));
  return [...lost.map((value) => 'does not know the value ' + show(value)), ...added.map((value) => 'has the new value ' + show(value))];
}

function ruleDifferences(old, now, isAsked) {
  const found = [];
  for (const rule of limits) {
    const [was, is] = [old.rules[rule], now.rules[rule]];
    if (show(was) === show(is)) continue;
    if (is === undefined) found.push('has no ' + rule + ', it was ' + show(was));
    else if (was !== undefined) found.push('has the ' + rule + ' ' + show(is) + ' instead of ' + show(was));
    // An answer that promises more than before disturbs nobody. A request that is refused now does.
    else if (isAsked) found.push('has the new ' + rule + ' ' + show(is));
  }
  return found;
}

function fieldDifferences(old, now, isAsked, path) {
  const found = [];
  for (const [name, { shape, isRequired }] of old.fields) {
    const at = path + '/' + name;
    const is = now.fields.get(name);
    if (!is) {
      found.push(at + ' is missing');
      continue;
    }
    if (isRequired && !is.isRequired) found.push(at + (isAsked ? ' can be left out now' : ' is not always there any more'));
    if (!isRequired && is.isRequired && isAsked) found.push(at + ' is required now');
    found.push(...shapeDifferences(shape, is.shape, isAsked, at));
  }
  const added = [...now.fields].filter(([name, { isRequired }]) => isAsked && isRequired && !old.fields.has(name));
  found.push(...added.map(([name]) => path + '/' + name + ' is new and required'));
  return found;
}

function otherDifferences(old, now, isAsked, path) {
  const [was, is] = [old.others, now.others];
  if (isObject(was)) return isObject(is) ? shapeDifferences(was, is, isAsked, path + '/*') : [path + '/* is missing'];
  if (was === true && (is === false || isObject(is))) return [path + '/* is limited now'];
  return was === false && is !== false && isAsked ? [(path || '/') + ' takes members it does not know'] : [];
}

// Every old form against the new one that is nearest to it.
function formDifferences(old, now, isAsked, path) {
  const forms = now.forms.length ? now.forms : [{ ...now, forms: [] }];
  return old.forms.flatMap((form) => {
    const compared = forms.map((candidate) => shapeDifferences(form, candidate, isAsked, path));
    return compared.sort((one, other) => one.length - other.length)[0];
  });
}

// What a client of the old schema finds changed. `isAsked` is true for what a client sends.
export function shapeDifferences(old, now, isAsked, path = '') {
  const at = path || '/';
  const own = [...typeDifferences(old, now), ...valueDifferences(old, now), ...ruleDifferences(old, now, isAsked)];
  const found = own.map((text) => at + ' ' + text);
  found.push(...fieldDifferences(old, now, isAsked, path), ...otherDifferences(old, now, isAsked, path));
  if (old.items) found.push(...shapeDifferences(old.items, now.items ?? empty(), isAsked, path + '/[]'));
  if (old.forms.length) found.push(...formDifferences(old, now, isAsked, path));
  return [...new Set(found)];
}
