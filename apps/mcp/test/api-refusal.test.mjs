import assert from 'node:assert/strict';
import { test } from 'node:test';
import { apiReason, apiRefusal } from '../dist/api-refusal.js';

test('a refusal carries the sentence the API wrote', () => {
  const body = JSON.stringify({ statusCode: 409, message: 'Shortlist this prospect first.', error: 'Conflict' });
  assert.equal(apiRefusal(409, body), 'Research API returned HTTP 409: Shortlist this prospect first.');
});

test('every validation message is kept, in order', () => {
  const body = JSON.stringify({ statusCode: 400, message: ['name must be shorter', ' ', 'domain must be a host'] });
  assert.equal(apiReason(body), 'name must be shorter domain must be a host');
});

test('a body without a written reason falls back to the generic hint', () => {
  const fallback = 'Research API returned HTTP 502. Check the project, input and access.';
  assert.equal(apiRefusal(502, '<html>Bad gateway</html>'), fallback);
  assert.equal(apiRefusal(502, ''), fallback);
  assert.equal(apiRefusal(502, 'null'), fallback);
  assert.equal(apiRefusal(502, JSON.stringify({ message: { nested: true } })), fallback);
});

test('a long reason is cut to 500 characters', () => {
  const body = JSON.stringify({ message: 'a'.repeat(900) });
  assert.equal(apiReason(body).length, 500);
});
