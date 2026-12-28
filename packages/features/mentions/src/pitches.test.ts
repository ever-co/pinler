// SPDX-License-Identifier: Apache-2.0
import type { Pitch, PitchCheck } from '@ever-pinler/runtime-api-client/api';
import { beforeAll, expect, test } from 'vitest';
import {
  approveHint,
  batchApprovalLine,
  connectedWriters,
  contactLabel,
  contactsLine,
  copyText,
  fieldsOf,
  handoffLine,
  hasChanges,
  isBeingWritten,
  pitchChanges,
  pitchKindLabel,
  pitchKindOf,
  pitchKinds,
  pitchLine,
  pitchMovedLine,
  pitchName,
  pitchStateOf,
  readyForBatch,
  senderFields,
  senderInput,
  senderSavedLine,
  sendRouteLabel,
  sendRouteOf,
  sendRoutes,
  sentInput,
  wentOutLine,
  writingLine,
} from './pitches.ts';
import { mentionsTexts } from './texts/texts.ts';

beforeAll(() => mentionsTexts.load());

const optOut = 'If you would rather not hear from me about this, reply and I will not write again.';
const titled = { prospect: { address: 'https://a.example/list', host: 'a.example', title: 'Best tools' } };
const blocking: PitchCheck = { code: 'missing-sender', severity: 'blocking', message: 'Say who the pitch is from.' };
const warning: PitchCheck = { code: 'long-pitch', severity: 'warning', message: 'The pitch has 200 words.' };
const written = { body: 'Hi Dana, a tenth app for your list.' };
const pitch = (change: Partial<Pitch>): Pitch => ({
  id: 'p',
  prospectId: 'q',
  prospect: { address: 'https://blog.example.org/best-booking', host: 'blog.example.org', title: null },
  kind: 'add-to-list',
  state: 'draft',
  recipient: 'editor@blog.example.org',
  recipientName: 'the editor',
  targetUrl: 'https://slotwise.example.com/',
  subject: '',
  body: '',
  footer: '',
  consentRegion: null,
  checks: [],
  contentHash: 'a'.repeat(64),
  approved: false,
  approvedAt: null,
  revision: 1,
  origin: 'person',
  writing: null,
  sentAt: null,
  sentVia: null,
  sentNote: null,
  skipReason: null,
  pageRead: true,
  threadId: null,
  purpose: 'pitch',
  createdAt: '2026-12-20T09:30:00.000Z',
  updatedAt: '2026-12-20T09:30:00.000Z',
  ...change,
});
const beingWritten = {
  state: 'running',
  writerId: 'test-writer',
  error: null,
  model: null,
  inputTokens: null,
  outputTokens: null,
  requestedAt: null,
  startedAt: null,
  finishedAt: null,
} as const;

test('the four kinds of request read as what the pitch asks for', () => {
  expect(pitchKinds.map(pitchKindLabel)).toEqual([
    'Turn a mention into a link',
    'Add to a list',
    'Update a page answers cite',
    'Suggest a resource',
  ]);
});

test('a word that is no state, kind or way of sending falls back to the first one', () => {
  expect([pitchStateOf('approved'), pitchStateOf('lost')]).toEqual(['approved', 'draft']);
  expect([pitchKindOf('add-to-list'), pitchKindOf('')]).toEqual(['add-to-list', 'link-mention']);
  expect([sendRouteOf('agent'), sendRouteOf('pigeon')]).toEqual(['agent', 'copy']);
});

test('the kinds of contact and the ways of sending go by plain names', () => {
  expect((['email', 'author', 'author-page', 'contact-page'] as const).map(contactLabel)).toEqual([
    'E-mail',
    'Author',
    'Author page',
    'Contact page',
  ]);
  expect(sendRoutes.map(sendRouteLabel)).toEqual(['From my mail app', 'Pasted into another tool', 'My agent sent it']);
});

test('a pitch reads as the page it is about', () => {
  expect(pitchName(pitch({}))).toBe('blog.example.org/best-booking');
  expect(pitchName(pitch(titled))).toBe('Best tools');
});

test('a row says what the pitch asks for, where it goes, and when it changed or went out', () => {
  expect(pitchLine(pitch({}))).toMatch(/^Add to a list · To editor@blog\.example\.org · Changed ./);
  expect(pitchLine(pitch({ recipient: null }))).toMatch(/^Add to a list · No address yet · Changed ./);
  expect(pitchLine(pitch({ sentAt: '2026-12-21T09:30:00.000Z' }))).toMatch(/ · Sent ./);
});

test('only the edited fields are sent, and an emptied recipient is removed', () => {
  const saved = pitch({});
  const fields = fieldsOf(saved);
  expect(hasChanges(pitchChanges(saved, fields))).toBe(false);
  expect(
    pitchChanges(saved, { ...fields, recipient: ' Dana@Blog.example.org ', recipientName: ' Dana ', subject: 'Hello', kind: 'suggest-resource' }),
  ).toEqual({ kind: 'suggest-resource', recipient: 'dana@blog.example.org', recipientName: 'Dana', subject: 'Hello' });
  expect(pitchChanges(saved, { ...fields, recipient: '  ', recipientName: '' })).toEqual({ recipient: null, recipientName: null });
  expect(pitchChanges(saved, { ...fields, targetUrl: '' })).toEqual({});
  expect(pitchChanges(saved, { ...fields, targetUrl: 'https://slotwise.example.com/pricing' })).toEqual({
    targetUrl: 'https://slotwise.example.com/pricing',
  });
  expect(fieldsOf(pitch({ recipient: null, recipientName: null }))).toMatchObject({ recipient: '', recipientName: '' });
});

test('the approval waits for saved edits and for every blocking check', () => {
  expect(approveHint(pitch({ checks: [warning] }), false)).toBeUndefined();
  expect(approveHint(pitch({}), true)).toBe('Save your edits first: the checks and the approval cover the saved pitch.');
  expect(approveHint(pitch({ checks: [blocking, warning] }), false)).toBe('Fix the check marked to fix, then approve.');
  expect(approveHint(pitch({ checks: [blocking, blocking] }), false)).toBe('Fix the 2 checks marked to fix, then approve.');
});

test('writing says who writes it, and why it failed', () => {
  const writers = [{ id: 'test-writer', name: 'Test model' }];
  expect([isBeingWritten(null), isBeingWritten({ state: 'running' }), isBeingWritten({ state: 'failed' })]).toEqual([false, true, false]);
  expect(writingLine({ state: 'queued', writerId: 'test-writer', error: null }, writers)).toBe('Test model starts on it in a moment.');
  expect(writingLine({ state: 'running', writerId: 'gone', error: null }, writers)).toBe(
    'The writing model is writing it. This takes a minute or two.',
  );
  expect(writingLine({ state: 'done', writerId: 'test-writer', error: null }, writers)).toBe(
    'Test model wrote this version. Read it before you approve it.',
  );
  expect(writingLine({ state: 'failed', writerId: 'test-writer', error: 'The key was refused.' }, writers)).toBe(
    'The last attempt to write it failed. The key was refused.',
  );
  expect(writingLine({ state: 'failed', writerId: null, error: null }, writers)).toBe('The last attempt to write it failed.');
});

test('only a connected writing model can write a pitch', () => {
  const provider = {
    id: 'test-writer',
    name: 'Test model',
    summary: '',
    kind: 'writing',
    capabilities: [],
    credentialFields: [],
    operations: {},
    enabled: true,
    configured: true,
  } as const;
  const others = [
    { ...provider, id: 'off', enabled: false },
    { ...provider, id: 'no-key', configured: false },
    { ...provider, id: 'answers', kind: 'answers' as const },
  ];
  const listed = [...others, provider].map((one) => ({ ...one, capabilities: [], credentialFields: [] }));
  expect(connectedWriters(listed).map(({ id }) => id)).toEqual(['test-writer']);
});

test('contacts say what Pinler read and what to do when it found nothing', () => {
  expect(contactsLine({ state: null, contacts: [] })).toBe(
    "Pinler has not looked for contacts yet. It reads the page and its site's contact page, nothing else.",
  );
  expect(contactsLine({ state: 'gone', contacts: [] })).toBe(
    'The page is gone, so it shows no contacts. Skip this pitch, or reach the site another way.',
  );
  expect(contactsLine({ state: 'unreadable', contacts: [] })).toBe(
    'Pinler could not read the page. Read it again later, or find an address on the site yourself.',
  );
  expect(contactsLine({ state: 'found', contacts: [] })).toBe(
    "The page and its contact page show no address or author. Copy the pitch into the site's contact form.",
  );
  const contact = { kind: 'email', value: 'editor@blog.example.org', label: null, page: 'https://blog.example.org/', role: true } as const;
  expect(contactsLine({ state: 'found', contacts: [contact] })).toBeUndefined();
});

test('saving the sender says how many open pitches need approving again', () => {
  expect(senderSavedLine(0)).toBe('Saved.');
  expect(senderSavedLine(1)).toBe('Saved. 1 open pitch got the new footer and needs approving again.');
  expect(senderSavedLine(3)).toBe('Saved. 3 open pitches got the new footer and need approving again.');
});

test('the sender form starts with the suggested opt-out line and sends blanks as nothing', () => {
  expect(senderFields({ sender: null, defaultOptOut: optOut })).toEqual({ name: '', company: '', postalAddress: '', optOut });
  const saved = { name: 'Marie Laurent', company: null, postalAddress: '1 Example Street', optOut: null };
  expect(senderFields({ sender: saved, defaultOptOut: optOut })).toEqual({
    name: 'Marie Laurent',
    company: '',
    postalAddress: '1 Example Street',
    optOut: '',
  });
  expect(senderInput({ name: ' Marie Laurent ', company: ' ', postalAddress: '1 Example Street', optOut: '' })).toEqual(saved);
});

test('a pitch that changes state says where it went', () => {
  expect(pitchMovedLine(pitch({ ...titled, state: 'sent' }))).toBe('Marked the pitch for Best tools as sent. It is under Sent now.');
  expect(pitchMovedLine(pitch({ ...titled, state: 'skipped' }))).toBe('Skipped the pitch for Best tools. It is under Skipped now.');
  expect(pitchMovedLine(pitch({ ...titled, state: 'approved' }))).toBe('Approved the pitch for Best tools. It is under Approved now.');
  expect(pitchMovedLine(pitch(titled))).toBe('The pitch for Best tools is a draft again. It is under Draft now.');
});

test('the hand-off copies the subject, a blank line and the text, and says why there is no mail app link', () => {
  const handoff = { to: 'editor@blog.example.org', subject: 'A tenth app', text: 'Hi Dana,\n\nMarie', mailto: 'mailto:editor@blog.example.org' };
  expect(copyText(handoff)).toBe('A tenth app\n\nHi Dana,\n\nMarie');
  expect(handoffLine(handoff)).toBeUndefined();
  expect(handoffLine({ to: null, mailto: null })).toBe(
    "The pitch has no address. Copy the text into the site's contact form or your mail app.",
  );
  expect(handoffLine({ ...handoff, mailto: null })).toBe(
    'The text is too long to open in a mail app in one go. Copy it into a new e-mail instead.',
  );
});

test('marking a pitch as sent names the hand-off that was read, with a note only when one was typed', () => {
  const contentHash = 'b'.repeat(64);
  expect(sentInput({ contentHash }, 'mail-app', '  ')).toEqual({ contentHash, via: 'mail-app' });
  expect(sentInput({ contentHash }, 'copy', ' From my work address ')).toEqual({ contentHash, via: 'copy', note: 'From my work address' });
});

test('a pitch that went out says how, with the note a person left', () => {
  const sentAt = '2026-12-21T09:30:00.000Z';
  expect(wentOutLine(pitch({ sentAt, sentVia: 'mail-app' }))).toMatch(/^Sent .+, from my mail app\.$/);
  expect(wentOutLine(pitch({ sentAt, sentVia: 'copy', sentNote: 'With their form' }))).toMatch(/, pasted into another tool\. With their form$/);
  expect(wentOutLine(pitch({ sentAt }))).toMatch(/^Sent .+\.$/);
});

test('a draft joins a batch approval once it is written, unblocked and idle', () => {
  expect(readyForBatch(pitch(written))).toBe(true);
  expect(readyForBatch(pitch({}))).toBe(false);
  expect(readyForBatch(pitch({ ...written, approved: true, state: 'approved' }))).toBe(false);
  expect(readyForBatch(pitch({ ...written, checks: [blocking] }))).toBe(false);
  expect(readyForBatch(pitch({ ...written, checks: [warning] }))).toBe(true);
  expect(readyForBatch(pitch({ ...written, writing: beingWritten }))).toBe(false);
});

test('a batch approval line counts the approved pitches and names the skipped ones', () => {
  const names = new Map([['p1', 'Best booking apps']]);
  const skipped = [{ index: 1, pitchId: 'p1', reason: 'The pitch changed since you read it.' }];
  expect(batchApprovalLine({ approved: [], skipped: [], summary: { approved: 2, skipped: 0 } }, names)).toBe('Approved 2 pitches.');
  expect(batchApprovalLine({ approved: [], skipped, summary: { approved: 1, skipped: 1 } }, names)).toBe(
    'Approved 1 pitch. Best booking apps stays a draft: The pitch changed since you read it.',
  );
  const unnamed = [{ index: 0, pitchId: null, reason: 'Gone.' }];
  expect(batchApprovalLine({ approved: [], skipped: unnamed, summary: { approved: 0, skipped: 1 } }, names)).toBe(
    'No pitch was approved. One pitch stays a draft: Gone.',
  );
});
