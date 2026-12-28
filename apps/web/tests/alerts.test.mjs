import assert from 'node:assert/strict';
import test from 'node:test';
import { alertHeadline, alertSource, linksToSubmissions, opensMentions } from '../src/lib/alerts.ts';

const alert = { trigger: 'run-failed', previousPosition: null, currentPosition: null, providerId: 'serpapi', capability: 'rank',
  scheduleId: null };

test('an alert says what happened and where it came from', () => {
  assert.equal(alertHeadline(alert), 'Research check failed');
  assert.equal(alertHeadline({ ...alert, trigger: 'rank-changed', previousPosition: 3, currentPosition: 7 }),
    'Organic rank moved from 3 to 7');
  assert.equal(alertSource(alert), 'serpapi · rank · Manual');
  assert.equal(alertSource({ ...alert, scheduleId: 'schedule-1' }), 'serpapi · rank · Scheduled');
  const removed = { ...alert, trigger: 'listing-removed', providerId: 'pinler', capability: 'listing-check' };
  assert.equal(alertHeadline(removed), 'A destination no longer lists this product');
  assert.equal(alertSource(removed), 'Listing check');
  const waiting = { ...alert, trigger: 'outreach-needs-you', providerId: 'pinler', capability: 'outreach-reply' };
  assert.equal(alertHeadline(waiting), 'A reply needs you');
  assert.equal(alertSource(waiting), 'Outreach reply');
  const drafted = { ...alert, trigger: 'pitch-drafted', providerId: 'pinler', capability: 'pitch-draft' };
  assert.equal(alertHeadline(drafted), 'A draft is ready to read');
  assert.equal(alertSource(drafted), 'Pitch draft');
  const found = { ...alert, trigger: 'mention-live', providerId: 'pinler', capability: 'placement-check' };
  assert.equal(alertHeadline(found), 'A page now mentions this product');
  assert.equal(alertSource(found), 'Placement check');
  const lost = { ...alert, trigger: 'mention-removed', providerId: 'pinler', capability: 'placement-check' };
  assert.equal(alertHeadline(lost), 'A page no longer mentions this product');
  assert.equal(alertSource(lost), 'Placement check');
  const triggers = ['listing-removed', 'outreach-needs-you', 'pitch-drafted', 'mention-live', 'mention-removed'];
  assert.deepEqual(triggers.map(opensMentions), [false, true, true, true, true]);
  const weekly = { ...alert, trigger: 'submissions-weekly', providerId: 'pinler', capability: 'submission-digest' };
  assert.equal(alertHeadline(weekly), 'Submissions changed this week');
  assert.equal(alertSource(weekly), 'Weekly summary');
  assert.deepEqual(['listing-removed', 'submissions-weekly', 'run-failed'].map(linksToSubmissions), [true, true, false]);
});
