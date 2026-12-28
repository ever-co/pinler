import assert from 'node:assert/strict';
import { test } from 'node:test';
import { addressExample, canSendAgain, pingLine, sendingSoon } from '../src/lib/publishing.ts';

const ping = { id: 'p1', articleId: 'a1', articleTitle: 'How to cut salon no-shows', event: 'article.published',
  url: 'https://slotwise.example.com/blog/salon-no-shows', state: 'queued', attempts: 0,
  availableAt: '2026-12-08T10:00:00Z', responseStatus: null, error: null, sentAt: null,
  createdAt: '2026-12-08T10:00:00Z', updatedAt: '2026-12-08T10:00:00Z' };

test('an IndexNow line names the address and what happened to it', () => {
  const address = 'https://slotwise.example.com/blog/salon-no-shows';
  assert.equal(pingLine(ping), 'Published ' + address + ': waiting to be sent.');
  assert.equal(pingLine({ ...ping, state: 'sent', responseStatus: 202 }),
    'Published ' + address + ': search engines received it.');
  const missingKey = 'The search engines did not find the key at https://slotwise.example.com/k.txt.';
  assert.equal(pingLine({ ...ping, attempts: 1, error: missingKey }), 'Published ' + address + ': Pinler tries again. ' + missingKey);
  assert.equal(pingLine({ ...ping, event: 'article.unpublished', state: 'failed', error: 'IndexNow was turned off.' }),
    'Unpublished ' + address + ': not sent. IndexNow was turned off.');
});

test('a sent or failed address can be sent again, and the log refreshes while one is due', () => {
  assert.equal(canSendAgain({ ...ping, state: 'sent' }), true);
  assert.equal(canSendAgain(ping), false);
  const now = Date.parse('2026-12-08T10:00:30Z');
  assert.equal(sendingSoon([ping], now), true);
  assert.equal(sendingSoon([{ ...ping, state: 'sent' }], now), false);
});

test('the address example uses the project domain', () => {
  assert.equal(addressExample('slotwise.example.com'), 'https://slotwise.example.com/blog/{slug}');
});
