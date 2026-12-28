import assert from 'node:assert/strict';
import { test } from 'node:test';
import { linkedLists } from '../dist/list-links.js';

const readme = [
  '# Awesome Example [![Awesome](https://awesome.re/badge.svg)](https://github.com/sindresorhus/awesome)',
  '',
  '## Related lists',
  '',
  '- [Awesome Postgres](https://github.com/example-org/awesome-postgres) - Databases.',
  '- [Awesome Go](https://github.com/example-org/Awesome-Go/) - The same list again below.',
  '- [Postgres tools](https://github.com/example-org/pg-tools) - A tool, not a list.',
  '- [A guide inside a list](https://github.com/example-org/awesome-guides/blob/main/guide.md)',
  '- [Mirror](https://www.github.com/example-org/awesome-mirror.git#readme)',
  '- [Itself](https://github.com/Example-Org/Awesome-Example)',
  '- <https://github.com/example-org/awesome-go>',
  '- [Elsewhere](https://gitlab.com/example-org/awesome-gitlab)',
].join('\n');

test('a list file names the other lists it links to, once each, without itself or the badge index', () => {
  assert.deepEqual(linkedLists(readme, 'example-org/awesome-example'),
    ['example-org/awesome-postgres', 'example-org/Awesome-Go', 'example-org/awesome-mirror']);
});

test('a file without links to lists names none', () => {
  assert.deepEqual(linkedLists('- [Pg Bridge](https://github.com/example-org/pg-bridge) - Query PostgreSQL.', 'a/b'), []);
});

test('a list of lists is read up to a hundred of them', () => {
  const many = Array.from({ length: 150 }, (_, index) => '- https://github.com/example-org/awesome-' + index).join('\n');
  const found = linkedLists(many, 'example-org/awesome-lists');
  assert.equal(found.length, 100);
  assert.equal(found[99], 'example-org/awesome-99');
});
