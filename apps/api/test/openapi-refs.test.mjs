import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import { parse } from 'yaml';

const contract = parse(await readFile(new URL('../openapi.yaml', import.meta.url), 'utf8'));

function localReferences(node, found = new Set()) {
  if (Array.isArray(node)) {
    for (const item of node) localReferences(item, found);
    return found;
  }
  if (!node || typeof node !== 'object') return found;
  for (const [key, value] of Object.entries(node)) {
    const local = key === '$ref' && typeof value === 'string' && value.startsWith('#/');
    if (local) found.add(value);
    else localReferences(value, found);
  }
  return found;
}

function resolves(reference) {
  const segments = reference.slice(2).split('/').map(segment => segment.replaceAll('~1', '/').replaceAll('~0', '~'));
  let node = contract;
  for (const segment of segments) {
    if (!node || typeof node !== 'object' || !(segment in node)) return false;
    node = node[segment];
  }
  return true;
}

test('every reference in the served contract points to a defined component', () => {
  const references = [...localReferences(contract)];
  assert.ok(references.length > 0);
  assert.deepEqual(references.filter(reference => !resolves(reference)), []);
});
