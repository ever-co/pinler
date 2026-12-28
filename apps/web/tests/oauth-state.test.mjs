import test from 'node:test';
import assert from 'node:assert/strict';
import { makeGrant, readGrant } from '../src/lib/provider-oauth.mjs';

test('Google authorization binds the returned state and current web session to a short-lived flow', () => {
  const props = {
    provider: 'search-console',
    session: 'session-one',
    state: 'test',
    returnTo: 'https://other.example/',
    expiresAt: new Date(60000).toISOString()
  };
  const cookie = makeGrant(props, 1000);
  assert.equal(readGrant({ ...props, cookie }, 2000)?.path, '/providers');
  assert.equal(readGrant({ ...props, cookie, state: 'other' }, 2000), null);
  assert.equal(readGrant({ ...props, cookie, session: 'session-two' }, 2000), null);
  assert.equal(readGrant({ ...props, cookie }, 60000), null);
  assert.equal(readGrant({ ...props, cookie: 'bad' }, 2000), null);
});
