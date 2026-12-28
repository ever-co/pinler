import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  approveHint, batchApprovalLine, contactsLine, copyText, fieldsOf, handoffLine, hasChanges, kindLabels, pitchChanges, pitchesQuery,
  pitchCount, pitchMovedLine, pitchName, readyForBatch, senderFields, senderInput, senderSavedLine, sentInput, writingLine, writingUnderway,
} from '../src/lib/pitches.ts';

const optOut = 'If you would rather not hear from me about this, reply and I will not write again.';
const pitch = (change) => ({ id: 'p', prospectId: 'q',
  prospect: { address: 'https://blog.example.org/best-booking', host: 'blog.example.org', title: null },
  kind: 'add-to-list', state: 'draft', recipient: 'editor@blog.example.org', recipientName: 'the editor',
  targetUrl: 'https://slotwise.example.com/', subject: '', body: '', footer: '', consentRegion: null, checks: [],
  contentHash: 'a'.repeat(64), approved: false, approvedAt: null, revision: 1, origin: 'person', writing: null,
  sentAt: null, sentVia: null, sentNote: null, skipReason: null, pageRead: true, createdAt: '', updatedAt: '',
  ...change });
const blocking = { code: 'missing-sender', severity: 'blocking', message: 'Say who the pitch is from.' };
const warning = { code: 'long-pitch', severity: 'warning', message: 'The pitch has 200 words.' };

test('the four kinds of request read as what the pitch asks for', () => {
  assert.deepEqual(Object.values(kindLabels), ['Turn a mention into a link', 'Add to a list',
    'Update a page answers cite', 'Suggest a resource']);
});

test('the list asks for one state a page at a time, and a pitch reads as the page it is about', () => {
  assert.equal(pitchesQuery('approved', 20, 40), 'state=approved&limit=20&offset=40');
  assert.equal(pitchName(pitch({})), 'blog.example.org/best-booking');
  assert.equal(pitchName(pitch({ prospect: { address: 'https://a.example', host: 'a.example', title: 'Best tools' } })),
    'Best tools');
});

test('only the edited fields are sent, and an emptied recipient is removed', () => {
  const saved = pitch({});
  assert.deepEqual(pitchChanges(saved, fieldsOf(saved)), {});
  assert.equal(hasChanges(pitchChanges(saved, fieldsOf(saved))), false);
  const edited = { ...fieldsOf(saved), recipient: ' Dana@Blog.example.org ', recipientName: ' Dana ', subject: 'Hello',
    kind: 'suggest-resource' };
  assert.deepEqual(pitchChanges(saved, edited), { kind: 'suggest-resource', recipient: 'dana@blog.example.org',
    recipientName: 'Dana', subject: 'Hello' });
  assert.deepEqual(pitchChanges(saved, { ...fieldsOf(saved), recipient: '  ', recipientName: '' }),
    { recipient: null, recipientName: null });
  assert.deepEqual(pitchChanges(saved, { ...fieldsOf(saved), targetUrl: '' }), {});
  assert.deepEqual(pitchChanges(saved, { ...fieldsOf(saved), targetUrl: 'https://slotwise.example.com/pricing' }),
    { targetUrl: 'https://slotwise.example.com/pricing' });
  assert.deepEqual(fieldsOf(pitch({ recipient: null, recipientName: null })).recipient, '');
});

test('the approval waits for saved edits and for every blocking check', () => {
  assert.equal(approveHint(pitch({ checks: [warning] }), false), null);
  assert.match(approveHint(pitch({ checks: [] }), true), /^Save your edits first/);
  assert.equal(approveHint(pitch({ checks: [blocking, warning] }), false), 'Fix the check marked to fix, then approve.');
  assert.equal(approveHint(pitch({ checks: [blocking, blocking] }), false),
    'Fix the 2 checks marked to fix, then approve.');
});

test('writing says who writes it, and why it failed', () => {
  const writers = [{ id: 'test-writer', name: 'Test model' }];
  assert.equal(writingUnderway(null), false);
  assert.equal(writingUnderway({ state: 'running' }), true);
  assert.equal(writingUnderway({ state: 'failed' }), false);
  assert.equal(writingLine({ state: 'queued', writerId: 'test-writer', error: null }, writers),
    'Test model starts on it in a moment.');
  assert.equal(writingLine({ state: 'running', writerId: 'gone', error: null }, writers),
    'The writing model is writing it. This takes a minute or two.');
  assert.equal(writingLine({ state: 'failed', writerId: 'test-writer', error: 'The key was refused.' }, writers),
    'The last attempt to write it failed. The key was refused.');
});

test('contacts say what Pinler read and what to do when it found nothing', () => {
  assert.match(contactsLine({ state: null, contacts: [] }), /^Pinler has not looked for contacts yet/);
  assert.match(contactsLine({ state: 'gone', contacts: [] }), /^The page is gone/);
  assert.match(contactsLine({ state: 'unreadable', contacts: [] }), /^Pinler could not read the page/);
  assert.match(contactsLine({ state: 'found', contacts: [] }), /contact form\.$/);
  const found = { kind: 'email', value: 'editor@blog.example.org', label: null, page: 'https://blog.example.org/', role: true };
  assert.equal(contactsLine({ state: 'found', contacts: [found] }), null);
});

test('saving the sender says how many open pitches need approving again', () => {
  assert.equal(senderSavedLine(0), 'Saved.');
  assert.equal(senderSavedLine(1), 'Saved. 1 open pitch got the new footer and needs approving again.');
  assert.equal(senderSavedLine(3), 'Saved. 3 open pitches got the new footer and need approving again.');
});

test('the sender form starts with the suggested opt-out line and sends blanks as nothing', () => {
  assert.deepEqual(senderFields({ sender: null, defaultOptOut: optOut }),
    { name: '', company: '', postalAddress: '', optOut });
  const saved = { name: 'Marie Laurent', company: null, postalAddress: '1 Example Street', optOut: null };
  assert.deepEqual(senderFields({ sender: saved, defaultOptOut: optOut }),
    { name: 'Marie Laurent', company: '', postalAddress: '1 Example Street', optOut: '' });
  assert.deepEqual(senderInput({ name: ' Marie Laurent ', company: ' ', postalAddress: '1 Example Street', optOut: '' }),
    { name: 'Marie Laurent', company: null, postalAddress: '1 Example Street', optOut: null });
});

test('a pitch that changes state says where it went', () => {
  const titled = { prospect: { address: 'https://a.example/list', host: 'a.example', title: 'Best tools' } };
  assert.equal(pitchMovedLine(pitch({ ...titled, state: 'sent' })),
    'Marked the pitch for Best tools as sent. It is under Sent now.');
  assert.equal(pitchMovedLine(pitch({ ...titled, state: 'skipped' })),
    'Skipped the pitch for Best tools. It is under Skipped now.');
  assert.equal(pitchMovedLine(pitch({ ...titled, state: 'approved' })),
    'Approved the pitch for Best tools. It is under Approved now.');
  assert.equal(pitchMovedLine(pitch({ ...titled, state: 'draft' })),
    'The pitch for Best tools is a draft again. It is under Draft now.');
});

test('the hand-off copies the subject, a blank line and the text, and says why there is no mail app link', () => {
  const handoff = { to: 'editor@blog.example.org', subject: 'A tenth app', text: 'Hi Dana,\n\nMarie',
    mailto: 'mailto:editor@blog.example.org?subject=A%20tenth%20app' };
  assert.equal(copyText(handoff), 'A tenth app\n\nHi Dana,\n\nMarie');
  assert.equal(handoffLine(handoff), null);
  assert.match(handoffLine({ ...handoff, to: null, mailto: null }), /^The pitch has no address/);
  assert.match(handoffLine({ ...handoff, mailto: null }), /^The text is too long/);
});

test('marking a pitch as sent names the hand-off that was read, with a note only when one was typed', () => {
  const handoff = { contentHash: 'b'.repeat(64) };
  assert.deepEqual(sentInput(handoff, 'mail-app', '  '), { contentHash: 'b'.repeat(64), via: 'mail-app' });
  assert.deepEqual(sentInput(handoff, 'copy', ' From my work address '),
    { contentHash: 'b'.repeat(64), via: 'copy', note: 'From my work address' });
});

test('a draft joins a batch approval once it is written, unblocked and idle', () => {
  const written = { body: 'Hi Dana, a tenth app for your list.' };
  assert.equal(readyForBatch(pitch(written)), true);
  assert.equal(readyForBatch(pitch({})), false);
  assert.equal(readyForBatch(pitch({ ...written, approved: true, state: 'approved' })), false);
  assert.equal(readyForBatch(pitch({ ...written, checks: [{ code: 'quote', severity: 'blocking', message: 'x' }] })), false);
  assert.equal(readyForBatch(pitch({ ...written, checks: [{ code: 'consent', severity: 'warning', message: 'x' }] })), true);
  assert.equal(readyForBatch(pitch({ ...written, writing: { state: 'running' } })), false);
});

test('a batch approval line counts the approved pitches and names the skipped ones', () => {
  const names = new Map([['p1', 'Best booking apps']]);
  const skipped = [{ index: 1, pitchId: 'p1', reason: 'The pitch changed since you read it.' }];
  assert.equal(batchApprovalLine({ approved: [], skipped: [], summary: { approved: 2, skipped: 0 } }, names),
    'Approved 2 pitches.');
  assert.equal(batchApprovalLine({ approved: [], skipped, summary: { approved: 1, skipped: 1 } }, names),
    'Approved 1 pitch. Best booking apps stays a draft: The pitch changed since you read it.');
  assert.equal(batchApprovalLine({ approved: [], skipped: [{ index: 0, pitchId: null, reason: 'Gone.' }],
    summary: { approved: 0, skipped: 1 } }, names), 'No pitch was approved. One pitch stays a draft: Gone.');
  assert.equal(pitchCount(1), '1 pitch');
});
