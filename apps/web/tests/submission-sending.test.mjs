import assert from 'node:assert/strict';
import test from 'node:test';
import { pinlerSends } from '../src/lib/submissions.ts';

const destination = { id: 'github:example-org/awesome-example', name: 'Awesome Example', kind: 'curated-list',
  url: 'https://github.com/example-org/awesome-example', description: null, method: 'github-pull-request', automation: 'automatic',
  verifiedAt: '2026-12-07', stale: false };

test('Pinler offers to send only to a list that lets it', () => {
  assert.equal(pinlerSends({ destination }), true);
  assert.equal(pinlerSends({ destination: { ...destination, automation: 'prepared' } }), false);
  assert.equal(pinlerSends({ destination: null }), false);
  assert.equal(pinlerSends({ destination: { ...destination, method: 'registry-api' } }), false);
});
