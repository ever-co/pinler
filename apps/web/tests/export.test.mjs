import assert from 'node:assert/strict';
import test from 'node:test';
import { observationCsv, outreachReportCsv, submissionReportCsv } from '../src/lib/export.ts';

test('CSV preserves quoting, Unicode, nulls and numeric values, and neutralizes formula-like strings', () => {
  const csv = observationCsv({
    id: 'run',
    providerId: 'test',
    capability: 'audit',
    createdAt: '2026-11-29',
    observations: [
      { kind: 'test', label: 'line, "one"\nwith éclair', value: -3, details: { count: 1 } },
      { kind: 'test', label: '  +something', value: '=formula' },
      { kind: 'test', label: '\ttab', value: null }
    ]
  });
  assert.ok(csv.startsWith('\uFEFF"run_id"'));
  assert.ok(csv.includes('"line, ""one""\nwith éclair","-3"'));
  assert.ok(csv.includes('"{""count"":1}"'));
  assert.ok(csv.includes(`"'  +something","'=formula"`));
  assert.ok(csv.includes('"\'\ttab",""'));
  assert.ok(csv.endsWith('\r\n'));
});

test('the results report has one line per entry, with the destination id when the catalog lost its name', () => {
  const listed = {
    submissionId: 'entry-1', destinationId: 'directory:example', destination: 'Example Directory', destinationKind: 'directory',
    method: 'web-form', state: 'needs_you', route: 'agent', address: 'https://directory.example.com/tools/pg-bridge',
    preparedAt: '2026-12-08T09:00:00.000Z', sentAt: '2026-12-08T09:02:00.000Z', stateSince: '2026-12-08T09:30:00.000Z',
    lastCheckedAt: null, link: null, indexable: null,
  };
  const gone = { ...listed, submissionId: 'entry-2', destinationId: 'directory:gone', destination: null, destinationKind: null,
    method: null, state: 'draft', route: null, address: null, sentAt: null, stateSince: null };
  const csv = submissionReportCsv([listed, gone]);
  assert.ok(csv.startsWith('\uFEFF'));
  const [header, first, second] = csv.slice(1).trimEnd().split('\r\n');
  assert.equal(header, '"destination","destination_kind","method","state","sent_by","address","prepared_at","first_sent_at",'
    + '"state_since","last_checked_at","destination_id","submission_id","link_to_product","page_indexable"');
  assert.equal(first, '"Example Directory","directory","web-form","needs you","agent","https://directory.example.com/tools/pg-bridge",'
    + '"2026-12-08T09:00:00.000Z","2026-12-08T09:02:00.000Z","2026-12-08T09:30:00.000Z","","directory:example","entry-1","",""');
  assert.equal(second, '"directory:gone","","","draft","","","2026-12-08T09:00:00.000Z","","","","directory:gone","entry-2","",""');
});

test('the results report says how each live listing links to the product and whether its page may be indexed', () => {
  const line = { submissionId: 'entry-1', destinationId: 'directory:example', destination: 'Example Directory',
    destinationKind: 'directory', method: 'web-form', state: 'listed', route: 'agent', address: null,
    preparedAt: '2026-12-08T09:00:00.000Z', sentAt: null, stateSince: null, lastCheckedAt: null };
  const href = 'https://pgbridge.example.com';
  const readings = [
    [{ found: true, href, rel: ['noopener'], followed: true }, true, '"followed","yes"'],
    [{ found: true, href, rel: ['nofollow', 'noopener'], followed: false }, true, '"not followed","yes"'],
    [{ found: false, href: null, rel: [], followed: false }, false, '"none","no"'],
    [null, null, '"",""'],
  ];
  for (const [link, indexable, cells] of readings) {
    const [, row] = submissionReportCsv([{ ...line, link, indexable }]).trimEnd().split('\r\n');
    assert.ok(row.endsWith('"entry-1",' + cells), row);
  }
});

test('the outreach report has one line per thread with a readable state', () => {
  const csv = outreachReportCsv([{ threadId: 't1', prospectId: 'p1', page: 'https://blog.example.org/best-booking',
    host: 'blog.example.org', title: '=Best booking apps', recipient: 'editor@blog.example.org', state: 'needs-you',
    sentAt: '2026-12-01T09:00:00.000Z', followUpsSent: 1, lastReplyAt: null, placementUrl: null,
    placementCheckedAt: '2026-12-02T09:00:00.000Z', placementProblem: 'The page is gone.',
    updatedAt: '2026-12-03T09:00:00.000Z' }]);
  const [header, row] = csv.slice(1).trim().split(String.fromCharCode(13, 10));
  assert.deepEqual(header.slice(1, -1).split('","'), ['page', 'title', 'recipient', 'state', 'sent_at',
    'follow_ups_sent', 'last_reply_at', 'placement_url', 'placement_checked_at', 'placement_problem', 'updated_at', 'thread_id']);
  assert.deepEqual(row.slice(1, -1).split('","'), ['https://blog.example.org/best-booking', "'=Best booking apps",
    'editor@blog.example.org', 'needs you', '2026-12-01T09:00:00.000Z', '1', '', '', '2026-12-02T09:00:00.000Z',
    'The page is gone.', '2026-12-03T09:00:00.000Z', 't1']);
});
