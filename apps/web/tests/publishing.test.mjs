import assert from 'node:assert/strict';
import { test } from 'node:test';
import { canSendAgain, deliveryLine, publishedPath, retryWaiting, sendingSoon } from '../src/lib/publishing.ts';

const delivery = { id: 'd1', webhookId: 'w1', articleId: 'a1', articleTitle: 'How to cut salon no-shows',
  event: 'article.published', revision: 1, state: 'queued', attempts: 0, availableAt: '2026-12-08T10:00:00Z',
  responseStatus: null, error: null, deliveredAt: null, createdAt: '2026-12-08T10:00:00Z', updatedAt: '2026-12-08T10:00:00Z' };

test('a delivery line says what happened to the event', () => {
  assert.equal(deliveryLine(delivery), 'Published "How to cut salon no-shows": waiting to be sent.');
  assert.equal(deliveryLine({ ...delivery, state: 'sending' }), 'Published "How to cut salon no-shows": sending now.');
  assert.equal(deliveryLine({ ...delivery, state: 'delivered', responseStatus: 200 }),
    'Published "How to cut salon no-shows": the site received it.');
  assert.equal(deliveryLine({ ...delivery, attempts: 1, error: 'The site answered 500.' }),
    'Published "How to cut salon no-shows": Pinler tries again. The site answered 500.');
  assert.equal(deliveryLine({ ...delivery, event: 'article.unpublished', state: 'failed', error: 'The webhook was removed.' }),
    'Unpublished "How to cut salon no-shows": not sent. The webhook was removed.');
});

test('a failed attempt with more to come waits for its next try', () => {
  assert.equal(retryWaiting({ ...delivery, attempts: 1, error: 'The site answered 500.' }), true);
  assert.equal(retryWaiting(delivery), false);
  assert.equal(retryWaiting({ ...delivery, state: 'failed', error: 'The webhook was removed.' }), false);
});

test('a settled event, or one waiting for its next try, can be sent again', () => {
  assert.equal(canSendAgain({ ...delivery, state: 'delivered' }), true);
  assert.equal(canSendAgain({ ...delivery, state: 'failed' }), true);
  assert.equal(canSendAgain({ ...delivery, attempts: 1, error: 'The site answered 500.' }), true);
  assert.equal(canSendAgain(delivery), false);
  assert.equal(canSendAgain({ ...delivery, state: 'sending' }), false);
});

test('the log refreshes only while an event is about to go out', () => {
  const now = Date.parse('2026-12-08T10:00:30Z');
  assert.equal(sendingSoon(undefined, now), false);
  assert.equal(sendingSoon([delivery], now), true);
  assert.equal(sendingSoon([{ ...delivery, state: 'sending', attempts: 2 }], now), true);
  const retry = { ...delivery, attempts: 1, error: 'The site answered 500.', availableAt: '2026-12-08T10:01:00Z' };
  assert.equal(sendingSoon([retry], now), true);
  assert.equal(sendingSoon([{ ...retry, availableAt: '2026-12-08T12:00:00Z' }], now), false);
  assert.equal(sendingSoon([{ ...delivery, state: 'delivered', attempts: 1 }], now), false);
});

test('the content API path names the project', () => {
  assert.equal(publishedPath('p1'), '/v1/projects/p1/content/published');
});
