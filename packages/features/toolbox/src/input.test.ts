// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { asBody, fieldsOf, labelOfName, problemOf, togetherOf, valuesOf } from './input.ts';

const schema = {
  type: 'object',
  properties: {
    url: { type: 'string', format: 'uri', title: 'Page address', examples: ['https://harbor-cafe.example.com/'] },
    limit: { type: 'integer', minimum: 1, maximum: 100, default: 20 },
    share: { type: 'number' },
    sameSite: { type: 'boolean', default: true },
    country: { type: 'string', enum: ['US', 'GB'] },
    domains: { type: 'array', items: { type: 'string' } },
    filters: { type: 'object', properties: {} },
    fullName: { type: 'string', format: 'email' },
  },
  required: ['url'],
  anyOf: [{ required: ['fullName'] }, { required: ['firstName', 'lastName'] }],
};

function formOf(values: Record<string, string>) {
  const form = new FormData();
  for (const [name, value] of Object.entries(values)) form.append(name, value);
  return form;
}

test('a schema becomes one field for each value, in its order, as a form can show it', () => {
  const fields = fieldsOf(schema);
  expect(fields.map(({ name, kind }) => `${name} ${kind}`)).toEqual([
    'url text',
    'limit integer',
    'share number',
    'sameSite boolean',
    'country choice',
    'domains lines',
    'filters json',
    'fullName text',
  ]);
  const [url, limit, , sameSite, country] = fields;
  expect(url).toMatchObject({ label: 'Page address', required: true, inputType: 'url', placeholder: 'https://harbor-cafe.example.com/', initial: '' });
  expect(limit).toMatchObject({ label: 'Limit', required: false, min: 1, max: 100, initial: '20' });
  expect(sameSite?.initial).toBe(true);
  expect(country?.choices).toEqual(['US', 'GB']);
  expect(fields.at(-1)?.inputType).toBe('email');
});

test('a schema that is no object gives no field', () => {
  expect(fieldsOf(undefined)).toEqual([]);
  expect(fieldsOf({ type: 'object' })).toEqual([]);
});

test('names read as words', () => {
  expect(labelOfName('fullName')).toBe('Full name');
  expect(labelOfName('page_url')).toBe('Page url');
  expect(labelOfName('domain')).toBe('Domain');
});

test('the groups of which one is needed are read from the schema', () => {
  expect(togetherOf(schema)).toEqual([['fullName'], ['firstName', 'lastName']]);
  expect(togetherOf({})).toEqual([]);
});

test('the values of a form are read in the types of the schema, and an empty field is left out', () => {
  const form = formOf({
    url: ' https://harbor-cafe.example.com/ ',
    limit: '5',
    share: '',
    country: JSON.stringify('GB'),
    domains: 'harbor-cafe.example.com\n\n green-bikes.example.com ',
    filters: '{"lang":"en"}',
  });
  const { values, problems } = valuesOf(fieldsOf(schema), form);
  expect(problems).toEqual([]);
  expect(values).toEqual({
    url: 'https://harbor-cafe.example.com/',
    limit: 5,
    sameSite: false,
    country: 'GB',
    domains: ['harbor-cafe.example.com', 'green-bikes.example.com'],
    filters: { lang: 'en' },
  });
});

test('a value that cannot be read is named, and nothing of it is sent', () => {
  const form = formOf({ url: 'https://harbor-cafe.example.com/', limit: '2.5', share: 'many', filters: '{lang' });
  const { values, problems } = valuesOf(fieldsOf(schema), form);
  expect(problems).toEqual([
    { path: 'limit', kind: 'integer' },
    { path: 'share', kind: 'number' },
    { path: 'filters', kind: 'json' },
  ]);
  expect(Object.keys(values)).toEqual(['url', 'sameSite']);
});

test('the problem of a field is found under its name, as the server names it', () => {
  const problems = [
    { path: 'url', message: 'must be a web address' },
    { path: 'input.limit', message: 'must be 100 or less' },
    { path: 'filters.lang', message: 'is not known' },
  ];
  expect(problemOf(problems, 'url')).toBe('must be a web address');
  expect(problemOf(problems, 'limit')).toBe('must be 100 or less');
  expect(problemOf(problems, 'filters')).toBe('is not known');
  expect(problemOf(problems, 'country')).toBeUndefined();
});

test('the values go to the client as they are', () => {
  const values = { url: 'https://harbor-cafe.example.com/' };
  expect(asBody(values)).toBe(values);
});
