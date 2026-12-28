import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { chosenWorkspace, isWorkspaceName } from '../src/lib/workspace-choice.mjs';

test('only a well-formed workspace name is sent on to the API', () => {
  assert.equal(chosenWorkspace('user:0f6c2a9e-3b1d-4c55-9a77-2d1e8f4b6c10'), 'user:0f6c2a9e-3b1d-4c55-9a77-2d1e8f4b6c10');
  assert.equal(chosenWorkspace('acme-agency'), 'acme-agency');
  for (const value of [undefined, '', 'user:short', 'Acme', 'acme agency', 'acme,other', 'a'.repeat(81), 'user:../x', 'acme\r\nx: y'])
    assert.equal(chosenWorkspace(value), undefined, String(value));
  assert.equal(isWorkspaceName(42), false);
});
