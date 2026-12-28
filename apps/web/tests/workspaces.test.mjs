import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { invitationLink, invitationToken, peopleHeading, personLabel, workspaceLabel } from '../src/lib/workspaces.ts';

test('a workspace is named after the person who owns it', () => {
  const shared = { tenant: 'user:0f6c2a9e-3b1d-4c55-9a77-2d1e8f4b6c10', role: 'editor', ownerName: 'Marie Laurent', ownerEmail: 'marie@example.com' };
  assert.equal(workspaceLabel(shared, true), 'Your workspace');
  assert.equal(workspaceLabel(shared, false), 'Marie Laurent’s workspace');
  assert.equal(workspaceLabel({ ...shared, ownerName: '  ' }, false), 'marie@example.com’s workspace');
  assert.equal(workspaceLabel({ tenant: 'acme-agency', role: 'viewer', ownerName: null, ownerEmail: null }, false), 'acme-agency');
  assert.equal(peopleHeading(shared, true), 'People in your workspace');
  assert.equal(peopleHeading(shared, false), 'People in Marie Laurent’s workspace');
  assert.equal(personLabel({ name: 'Tom Becker', email: 'tom@example.com' }), 'Tom Becker');
  assert.equal(personLabel({ name: '', email: 'tom@example.com' }), 'tom@example.com');
});

test('an invitation token travels in the address fragment only', () => {
  const token = 'A'.repeat(42) + '_';
  const link = invitationLink('https://app.example.com', token);
  assert.equal(link, 'https://app.example.com/join#' + token);
  assert.equal(new URL(link).search, '');
  assert.equal(invitationToken(new URL(link).hash), token);
  for (const hash of ['', '#', '#short', '#' + token + 'x', '#' + 'A'.repeat(42) + '/'])
    assert.equal(invitationToken(hash), null, hash);
});
