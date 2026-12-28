// SPDX-License-Identifier: Apache-2.0
// Compares a recorded value with a schema of the API document. A member that no part of the schema names is a difference, also
// where the schema would allow it: that is how a forgotten field is found.
//
// A recording writes `<id:1>` for a value that is another one in every run. Ids, times and days are checked as an example of
// their kind; what else stands for a value can be of any length and form.
import { resolve } from './api-document.mjs';

const samples = { id: '00000000-0000-4000-8000-000000000001', time: '2026-01-01T00:00:00.000Z', day: '2026-01-01' };
const numberMarks = new Set(['number', 'epoch']);
// Days are counted from the day of the recording and can lie before it.
const mark = /<(\w+):-?\d+>/g;
// A made-up token that would look like a real one to a scanner is written as `<36 times a>`.
const repeated = /<(\d+) times (.)>/g;

const formats = {
  uuid: /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i,
  'date-time': /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(\.\d+)?(Z|[+-]\d\d:\d\d)$/,
  date: /^\d{4}-\d\d-\d\d$/,
};
const ranges = { int32: [-(2 ** 31), 2 ** 31 - 1], uint32: [0, 2 ** 32 - 1], int16: [-(2 ** 15), 2 ** 15 - 1] };

const understood = new Set(['$ref', 'type', 'enum', 'const', 'format', 'pattern', 'minLength', 'maxLength', 'minimum', 'maximum',
  'exclusiveMinimum', 'exclusiveMaximum', 'multipleOf', 'minItems', 'maxItems', 'uniqueItems', 'items', 'prefixItems', 'properties',
  'required', 'additionalProperties', 'propertyNames', 'minProperties', 'maxProperties', 'allOf', 'oneOf', 'anyOf']);
const onlyDescribes = new Set(['title', 'description', 'default', 'example', 'examples', 'deprecated', 'readOnly', 'writeOnly',
  'discriminator', 'externalDocs', 'contentEncoding', 'contentMediaType', '$comment', 'xml']);

const isObject = (value) => value !== null && typeof value === 'object' && !Array.isArray(value);
// Without the numbers of the marks, so the same difference in two examples reads the same.
const show = (value) => {
  const text = JSON.stringify(value).replaceAll(mark, '<$1>');
  return text.length > 60 ? text.slice(0, 57) + '...' : text;
};
const difference = (path, text) => ({ path: path || '/', text });

// What is known about a recorded text: the text with examples in place of its marks, or null when only that it is a text.
function textOf(value) {
  const isKnown = [...value.matchAll(mark)].every(([, kind]) => Object.hasOwn(samples, kind));
  if (!isKnown) return null;
  return value.replaceAll(mark, (_, kind) => samples[kind]).replaceAll(repeated, (_, count, sign) => sign.repeat(Number(count)));
}

const standsForNumber = (value) => numberMarks.has(/^<(\w+):-?\d+>$/.exec(value)?.[1]);

function typesOf(value) {
  if (value === null) return ['null'];
  if (Array.isArray(value)) return ['array'];
  if (typeof value === 'number') return Number.isInteger(value) ? ['integer', 'number'] : ['number'];
  if (typeof value === 'string' && standsForNumber(value)) return ['string', 'integer', 'number'];
  return [typeof value];
}

function textDifferences(value, schema, path) {
  const text = textOf(value);
  if (text === null) return [];
  const { minLength = 0, maxLength = Infinity, pattern, format } = schema;
  const { length } = [...text];
  const found = [];
  if (length < minLength || length > maxLength) found.push(difference(path, 'has ' + length + ' characters'));
  if (pattern && !new RegExp(pattern, 'u').test(text)) found.push(difference(path, show(value) + ' is not written as ' + pattern));
  if (formats[format] && !formats[format].test(text)) found.push(difference(path, show(value) + ' is no ' + format));
  return found;
}

function numberDifferences(value, schema, path) {
  const [least, most] = ranges[schema.format] ?? [-Infinity, Infinity];
  const { minimum = least, maximum = most, exclusiveMinimum = -Infinity, exclusiveMaximum = Infinity, multipleOf } = schema;
  const isInside = value >= Math.max(minimum, least) && value <= Math.min(maximum, most) && value > exclusiveMinimum && value < exclusiveMaximum;
  const found = isInside ? [] : [difference(path, value + ' is outside the range')];
  if (multipleOf && !Number.isInteger(value / multipleOf)) found.push(difference(path, value + ' is no multiple of ' + multipleOf));
  return found;
}

function listDifferences(value, schema, path, document) {
  const { minItems = 0, maxItems = Infinity, uniqueItems, prefixItems = [], items } = schema;
  const found = [];
  if (value.length < minItems || value.length > maxItems) found.push(difference(path, 'has ' + value.length + ' entries'));
  const isRepeated = uniqueItems && new Set(value.map((entry) => JSON.stringify(entry))).size < value.length;
  if (isRepeated) found.push(difference(path, 'has an entry twice'));
  value.forEach((entry, at) => {
    const described = prefixItems[at] ?? items;
    if (described === false) found.push(difference(path + '/*', 'is not in the document'));
    else if (described) found.push(...differences(entry, described, document, path + '/*'));
  });
  return found;
}

function objectDifferences(value, schema, path, document) {
  const { properties = {}, required = [], additionalProperties, propertyNames, minProperties = 0, maxProperties = Infinity } = schema;
  const names = Object.keys(value);
  const found = required.filter((name) => !Object.hasOwn(value, name)).map((name) => difference(path + '/' + name, 'is missing in the recording'));
  if (names.length < minProperties || names.length > maxProperties) found.push(difference(path, 'has ' + names.length + ' members'));
  for (const name of names) {
    const described = Object.hasOwn(properties, name);
    if (described) found.push(...differences(value[name], properties[name], document, path + '/' + name));
    else if (isObject(additionalProperties)) found.push(...differences(value[name], additionalProperties, document, path + '/*'));
    if (!described && propertyNames) found.push(...differences(name, propertyNames, document, path + '/*'));
  }
  return found;
}

// The members this schema names itself, and whether it says that there can be others.
function describedBy(schema) {
  const { properties = {}, additionalProperties } = schema;
  const isFree = Object.keys(schema).every((word) => onlyDescribes.has(word) || word.includes('-'));
  const open = isFree || additionalProperties === true || isObject(additionalProperties);
  return { names: new Set(Object.keys(properties)), open };
}

const together = (parts) => ({
  found: parts.flatMap(({ found }) => found),
  names: new Set(parts.flatMap(({ names }) => [...names])),
  open: parts.some(({ open }) => open),
});

const strangersOf = (value, { names, open }) => (isObject(value) && !open ? Object.keys(value).filter((name) => !names.has(name)) : []);

// Of several forms the nearest counts, so its differences have names, and all of them when several are equally near.
function nearestForms(value, forms, path, document) {
  const compared = forms.map((form) => compare(value, form, path, document));
  const distances = compared.map((form) => form.found.length + strangersOf(value, form).length);
  const nearest = compared.filter((_, at) => distances[at] === Math.min(...distances));
  return nearest[0].found.length ? nearest[0] : together(nearest.filter(({ found }) => !found.length));
}

function compare(value, given, path, document) {
  if (given === true) return { found: [], names: new Set(), open: true };
  if (given === false) return { found: [difference(path, 'is not in the document')], names: new Set(), open: true };
  for (const word of Object.keys(given)) {
    // Pieces of a description stand among the rules in the old document, where its quotes are missing.
    const isProse = !/^\$?[a-zA-Z]+$/.test(word);
    const isKnown = understood.has(word) || onlyDescribes.has(word) || isProse;
    if (!isKnown) throw new Error('This check does not understand "' + word + '" in the schema at ' + (path || '/') + '.');
  }
  const { $ref: reference, ...schema } = given;
  const parts = [{ found: ownDifferences(value, schema, path, document), ...describedBy(schema) }];
  if (reference) {
    const isBare = describedBy(schema).open && schema.additionalProperties === undefined;
    if (isBare) parts.length = 0;
    parts.push(compare(value, resolve(document, { $ref: reference }), path, document));
  }
  if (schema.allOf) parts.push(...schema.allOf.map((part) => compare(value, part, path, document)));
  for (const forms of [schema.oneOf, schema.anyOf]) if (forms) parts.push(nearestForms(value, forms, path, document));
  return together(parts);
}

function ownDifferences(value, schema, path, document) {
  const allowed = schema.type === undefined ? null : [schema.type].flat();
  const types = typesOf(value);
  const hasType = !allowed || types.some((type) => allowed.includes(type));
  if (!hasType) return [difference(path, show(value) + ' is no ' + allowed.join(' or '))];
  const isKnownText = typeof value !== 'string' || textOf(value) !== null;
  const same = (wanted) => JSON.stringify(wanted) === JSON.stringify(value);
  if (isKnownText && schema.enum && !schema.enum.some(same)) return [difference(path, show(value) + ' is not one of the listed values')];
  if (isKnownText && schema.const !== undefined && !same(schema.const)) return [difference(path, show(value) + ' is not ' + show(schema.const))];
  if (typeof value === 'string') return textDifferences(value, schema, path);
  if (typeof value === 'number') return numberDifferences(value, schema, path);
  if (Array.isArray(value)) return listDifferences(value, schema, path, document);
  if (isObject(value)) return objectDifferences(value, schema, path, document);
  return [];
}

export function differences(value, schema, document, path = '') {
  const compared = compare(value, schema, path, document);
  const strangers = strangersOf(value, compared).map((name) => difference(path + '/' + name, 'is not in the document'));
  const all = [...compared.found, ...strangers];
  const seen = new Set();
  return all.filter((entry) => {
    const key = entry.path + ' ' + entry.text;
    const isNew = !seen.has(key);
    seen.add(key);
    return isNew;
  });
}
