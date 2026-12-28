import assert from 'node:assert/strict';
import { test } from 'node:test';
import { listingFacts, reportRow, timeline } from '../dist/submission-report.js';

const at = minute => new Date(Date.UTC(2026, 11, 8, 9, minute));
const event = (kind, state, minute) => ({ kind, state, createdAt: at(minute) });

test('the report says when an entry was sent and since when it stands where it is', () => {
  const listed = [event('prepared', 'draft', 0), event('approved', 'approved', 1), event('sent', 'sent', 2),
    event('checked', 'listed', 30), event('linked', 'listed', 40)];
  assert.deepEqual(timeline('listed', listed), { sentAt: at(2), stateSince: at(30) },
    'an event that keeps the state does not move the date');
  const again = [...listed, event('checked', 'removed', 50), event('prepared', 'draft', 55), event('approved', 'approved', 56),
    event('sent', 'sent', 57)];
  assert.deepEqual(timeline('sent', again), { sentAt: at(2), stateSince: at(57) }, 'the first send is kept');
  assert.deepEqual(timeline('draft', [event('prepared', 'draft', 0)]), { sentAt: null, stateSince: at(0) });
  assert.deepEqual(timeline('listed', [event('sent', 'sent', 2)]), { sentAt: at(2), stateSince: null },
    'a state the events do not reach has no date');
});

test('a report line names the destination and the address the entry went to', () => {
  const entry = { id: 'entry-1', destinationId: 'directory:example', state: 'listed', route: 'agent',
    receipt: { kind: 'listing', url: 'https://directory.example.com/tools/pg-bridge' }, createdAt: at(0), lastCheckedAt: at(45) };
  const events = [event('prepared', 'draft', 0), event('sent', 'sent', 2), event('checked', 'listed', 30)];
  assert.deepEqual(reportRow(entry, events, { name: 'Example Directory', kind: 'directory', method: 'web-form' }), {
    submissionId: 'entry-1', destinationId: 'directory:example', destination: 'Example Directory', destinationKind: 'directory',
    method: 'web-form', state: 'listed', route: 'agent', address: 'https://directory.example.com/tools/pg-bridge',
    preparedAt: at(0), sentAt: at(2), stateSince: at(30), lastCheckedAt: at(45), link: null, indexable: null,
  });
  const unknown = reportRow({ ...entry, receipt: null }, [], null);
  assert.deepEqual([unknown.destination, unknown.destinationKind, unknown.method, unknown.address], [null, null, null, null],
    'a destination gone from the catalog still gets its line');
});

test('a live listing reports the link the last check found and whether the page may be indexed', () => {
  const read = (kind, state, minute, detail) => ({ ...event(kind, state, minute), detail });
  const followed = { href: 'https://pgbridge.example.com', rel: [] };
  const marked = { href: 'https://pgbridge.example.com', rel: ['nofollow', 'ugc'] };
  const history = [read('sent', 'sent', 2, { address: 'https://directory.example.com/tools/pg-bridge' }),
    read('checked', 'listed', 30, { from: 'sent', link: followed, indexable: true }),
    read('linked', 'listed', 40, { link: marked })];
  assert.deepEqual(listingFacts('listed', history), {
    link: { found: true, href: 'https://pgbridge.example.com', rel: ['nofollow', 'ugc'], followed: false }, indexable: true,
  }, 'each fact comes from the last check that read it');
  const noLink = [...history, read('linked', 'listed', 50, { link: null, indexable: false })];
  assert.deepEqual(listingFacts('listed', noLink), { link: { found: false, href: null, rel: [], followed: false },
    indexable: false });
  const opened = [read('checked', 'listed', 30, { link: { href: 'https://pgbridge.example.com', rel: ['noopener'] } })];
  assert.equal(listingFacts('listed', opened).link.followed, true, 'a rel word search engines do not skip keeps it followed');
  assert.deepEqual(listingFacts('removed', [...noLink, read('checked', 'removed', 60, { from: 'listed' })]),
    { link: null, indexable: null }, 'an entry no longer listed has no live page to describe');
  assert.deepEqual(listingFacts('listed', [event('checked', 'listed', 30)]), { link: null, indexable: null },
    'a check from before links were read');
  assert.deepEqual(listingFacts('listed', [read('linked', 'listed', 30, { link: { href: 7 } })]).link, null,
    'a malformed reading is left out');
});
