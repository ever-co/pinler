import assert from 'node:assert/strict';
import { test } from 'node:test';
import { parseTemplate, renderTemplate, rowValues, TemplateError } from '../dist/page-template.js';

const fields = [
  { name: 'city', label: 'City', type: 'text', required: true },
  { name: 'shops', label: 'Shops', type: 'number', required: false },
  { name: 'streets', label: 'Streets', type: 'list', required: false },
  { name: 'guide', label: 'Guide', type: 'url', required: false },
];

test('a page template fills in fields, repeats a list and keeps a part only when its field has a value', () => {
  const nodes = parseTemplate('Barbers in {{city}}\n{{#if shops}}{{ shops }} shops.{{/if}}\n'
    + '{{#each streets}}- {{this}} in {{city}}\n{{/each}}All: {{streets}}', fields, 'The page template');
  assert.equal(renderTemplate(nodes, { city: 'Leeds', shops: 0, streets: ['Briggate', 'Call Lane'] }),
    'Barbers in Leeds\n0 shops.\n- Briggate in Leeds\n- Call Lane in Leeds\nAll: Briggate, Call Lane');
  assert.equal(renderTemplate(nodes, { city: 'Bristol' }), 'Barbers in Bristol\n\nAll: ');
  assert.equal(renderTemplate(parseTemplate('No tags at all', fields, 'The headline template'), {}), 'No tags at all');
});

test('a page template that names an unknown field, misuses a block or leaves one open is refused with its line', () => {
  const refused = (template, message) => assert.throws(() => parseTemplate(template, fields, 'The page template'),
    error => error instanceof TemplateError && error.message === message);
  refused('Hello\n{{town}}', 'The page template, line 2: "town" is not a field of this page set.');
  refused('{{#each city}}{{/each}}', 'The page template, line 1: {{#each}} needs a list field, and "city" is not one.');
  refused('{{this}}', 'The page template, line 1: {{this}} only works inside {{#each}}.');
  refused('{{#if shops}}\n\nopen', 'The page template, line 1: {{#if shops}} is never closed.');
  refused('{{/each}}', 'The page template, line 1: {{/each}} closes nothing that is open.');
  refused('{{#each streets}}{{/if}}', 'The page template, line 1: {{/if}} closes nothing that is open.');
  refused('{{#each}}', 'The page template, line 1: {{#each}} needs the name of a field.');
  refused('{{city town}}', 'The page template, line 1: "{{city town}}" is not a tag Pinler knows.');
  refused('{{> partial}}', 'The page template, line 1: "{{> partial}}" is not a tag Pinler knows.');
  refused('{{City}}', 'The page template, line 1: "{{City}}" is not a field name.');
});

test('a row is checked against the fields, and an empty value counts as missing', () => {
  assert.deepEqual(rowValues({ city: ' Leeds ', shops: '12', streets: [' Briggate '], guide: 'https://example.com/leeds' }, fields),
    { values: { city: 'Leeds', shops: 12, streets: ['Briggate'], guide: 'https://example.com/leeds' } });
  assert.deepEqual(rowValues({ city: 'Leeds', shops: '', streets: [] }, fields), { values: { city: 'Leeds' } });
  assert.deepEqual(rowValues({ shops: 3 }, fields), { reason: 'It needs a value for "city".' });
  assert.deepEqual(rowValues({ city: 'Leeds', town: 'x' }, fields), { reason: '"town" is not a field of this page set.' });
  assert.deepEqual(rowValues({ city: 'Leeds', shops: 'twelve' }, fields), { reason: 'The value of "shops" must be a number.' });
  assert.deepEqual(rowValues({ city: 'Leeds', guide: 'javascript:alert(1)' }, fields),
    { reason: 'The value of "guide" must be a web address starting with https:// or http://.' });
  assert.deepEqual(rowValues({ city: 'Leeds', streets: 'Briggate' }, fields),
    { reason: 'The value of "streets" must be a list of at most 50 texts.' });
  assert.deepEqual(rowValues({ city: 'x'.repeat(2001) }, fields),
    { reason: 'The value of "city" must be text of at most 2000 characters.' });
});
