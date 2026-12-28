import type { Writer } from './content';

export type PitchKind = 'link-mention' | 'add-to-list' | 'update-cited-page' | 'suggest-resource';
export type PitchState = 'draft' | 'approved' | 'sent' | 'skipped';
export type PitchOrigin = 'person' | 'agent' | 'pinler';
export type PitchSendRoute = 'mail-app' | 'copy' | 'agent';
export type PitchWriteState = 'queued' | 'running' | 'done' | 'failed';
export type PitchPurpose = 'pitch' | 'follow-up' | 'answer';
export type ContactKind = 'email' | 'author' | 'author-page' | 'contact-page';
export type ContactsState = 'found' | 'gone' | 'unreadable';

export interface ContactPoint {
  kind: ContactKind;
  value: string;
  label: string | null;
  page: string;
  role: boolean;
}

export interface ProspectContacts {
  prospectId: string;
  state: ContactsState | null;
  checkedAt: string | null;
  contacts: ContactPoint[];
}

export interface OutreachSender {
  name: string;
  company: string | null;
  postalAddress: string | null;
  optOut: string | null;
}

export interface OutreachSenderSettings {
  sender: OutreachSender | null;
  defaultOptOut: string;
}

export interface OutreachSenderSaved extends OutreachSenderSettings {
  sender: OutreachSender;
  pitchesUpdated: number;
}

export interface PitchCheck {
  code: string;
  severity: 'blocking' | 'warning';
  message: string;
}

export interface PitchWriting {
  state: PitchWriteState;
  writerId: string | null;
  error: string | null;
  model: string | null;
  inputTokens: number | null;
  outputTokens: number | null;
  requestedAt: string | null;
  startedAt: string | null;
  finishedAt: string | null;
}

export interface Pitch {
  id: string;
  prospectId: string;
  prospect: { address: string; host: string; title: string | null };
  kind: PitchKind;
  state: PitchState;
  recipient: string | null;
  recipientName: string | null;
  targetUrl: string;
  subject: string;
  body: string;
  footer: string;
  consentRegion: 'uk' | 'ca' | null;
  checks: PitchCheck[];
  contentHash: string;
  approved: boolean;
  approvedAt: string | null;
  revision: number;
  origin: PitchOrigin;
  writing: PitchWriting | null;
  sentAt: string | null;
  sentVia: PitchSendRoute | null;
  sentNote: string | null;
  skipReason: string | null;
  pageRead: boolean;
  threadId: string | null;
  purpose: PitchPurpose;
  createdAt: string;
  updatedAt: string;
}

export interface PitchDetail extends Pitch {
  pageText: string | null;
}

export interface PitchList {
  pitches: Pitch[];
  total: number;
  counts: Record<PitchState, number>;
  limit: number;
  offset: number;
}

export interface PitchHandoff {
  pitchId: string;
  state: 'approved' | 'sent';
  contentHash: string;
  to: string | null;
  subject: string;
  text: string;
  mailto: string | null;
}

// What the editor holds: every field as typed, empty when the pitch has none.
export interface PitchFields {
  kind: PitchKind;
  recipient: string;
  recipientName: string;
  targetUrl: string;
  subject: string;
  body: string;
}

export interface PitchChanges {
  kind?: PitchKind;
  recipient?: string | null;
  recipientName?: string | null;
  targetUrl?: string;
  subject?: string;
  body?: string;
}

export interface PitchSentInput {
  contentHash: string;
  via: PitchSendRoute;
  note?: string;
}

export interface SenderFields {
  name: string;
  company: string;
  postalAddress: string;
  optOut: string;
}

export const pitchLimits = { subject: 200, body: 5000, recipientName: 120, senderName: 120, company: 120,
  postalAddress: 300, optOut: 300, skipReason: 300, note: 300 };
export const pitchStates: PitchState[] = ['draft', 'approved', 'sent', 'skipped'];
export const pitchKinds: PitchKind[] = ['link-mention', 'add-to-list', 'update-cited-page', 'suggest-resource'];
export const sendRoutes: PitchSendRoute[] = ['mail-app', 'copy', 'agent'];
export const pitchStateLabels: Record<PitchState, string> = {
  draft: 'Draft', approved: 'Approved', sent: 'Sent', skipped: 'Skipped',
};
export const kindLabels: Record<PitchKind, string> = {
  'link-mention': 'Turn a mention into a link',
  'add-to-list': 'Add to a list',
  'update-cited-page': 'Update a page answers cite',
  'suggest-resource': 'Suggest a resource',
};
export const contactKindLabels: Record<ContactKind, string> = {
  email: 'E-mail', author: 'Author', 'author-page': 'Author page', 'contact-page': 'Contact page',
};
export const roleAddressLabel = 'Shared mailbox';
export const roleAddressHint = 'A team reads it, not one person.';
export const sendRouteLabels: Record<PitchSendRoute, string> = {
  'mail-app': 'From my mail app', copy: 'Pasted into another tool', agent: 'My agent sent it',
};
export const originLabels: Record<PitchOrigin, string> = { person: 'you', agent: 'your agent', pinler: 'Pinler' };

function countOf(count: number, one: string, many: string) {
  if (count === 1) return count + ' ' + one;
  return count + ' ' + many;
}

export function pitchesQuery(state: PitchState, limit: number, offset: number) {
  return new URLSearchParams({ state, limit: String(limit), offset: String(offset) }).toString();
}

export function pitchName(pitch: Pick<Pitch, 'prospect'>) {
  if (pitch.prospect.title) return pitch.prospect.title;
  return pitch.prospect.address.replace(/^https?:\/\//, '');
}

export function fieldsOf(pitch: Pitch): PitchFields {
  return { kind: pitch.kind, recipient: pitch.recipient ?? '', recipientName: pitch.recipientName ?? '',
    targetUrl: pitch.targetUrl, subject: pitch.subject, body: pitch.body };
}

function textOrNull(text: string) {
  const trimmed = text.trim();
  if (!trimmed) return null;
  return trimmed;
}

// Only the fields that differ from the saved pitch, in the shape the API takes. An empty recipient or greeting name
// clears it; the proposed page cannot be cleared.
export function pitchChanges(pitch: Pitch, fields: PitchFields): PitchChanges {
  const changes: PitchChanges = {};
  if (fields.kind !== pitch.kind) changes.kind = fields.kind;
  const recipient = textOrNull(fields.recipient.toLowerCase());
  if (recipient !== pitch.recipient) changes.recipient = recipient;
  const recipientName = textOrNull(fields.recipientName);
  if (recipientName !== pitch.recipientName) changes.recipientName = recipientName;
  const targetUrl = fields.targetUrl.trim();
  const newTarget = targetUrl !== '' && targetUrl !== pitch.targetUrl;
  if (newTarget) changes.targetUrl = targetUrl;
  if (fields.subject !== pitch.subject) changes.subject = fields.subject;
  if (fields.body !== pitch.body) changes.body = fields.body;
  return changes;
}

export function hasChanges(changes: PitchChanges) {
  return Object.keys(changes).length > 0;
}

export function blockingChecks(checks: PitchCheck[]) {
  return checks.filter(check => check.severity === 'blocking');
}

// Why the approval waits, or null when the pitch can be approved as saved.
export function approveHint(pitch: Pick<Pitch, 'checks'>, unsaved: boolean) {
  if (unsaved) return 'Save your edits first: the checks and the approval cover the saved pitch.';
  const blocking = blockingChecks(pitch.checks).length;
  if (blocking === 1) return 'Fix the check marked to fix, then approve.';
  if (blocking > 1) return 'Fix the ' + blocking + ' checks marked to fix, then approve.';
  return null;
}

export function writingUnderway(writing: Pick<PitchWriting, 'state'> | null | undefined) {
  if (!writing) return false;
  return writing.state === 'queued' || writing.state === 'running';
}

// A draft joins a batch approval once it has a text, nothing blocks it and Pinler is not writing it.
export function readyForBatch(pitch: Pick<Pitch, 'state' | 'approved' | 'body' | 'checks' | 'writing'>) {
  const isDraft = pitch.state === 'draft';
  const unapproved = !pitch.approved;
  const written = pitch.body.trim().length > 0;
  const clear = blockingChecks(pitch.checks).length === 0;
  const idle = !writingUnderway(pitch.writing);
  return isDraft && unapproved && written && clear && idle;
}

export type PitchBatchApproval = {
  approved: Pitch[];
  skipped: { index: number; pitchId: string | null; reason: string }[];
  summary: { approved: number; skipped: number };
};

export function pitchCount(count: number) {
  if (count === 1) return '1 pitch';
  return count + ' pitches';
}

// What a batch approval did, naming each pitch it left as a draft and why.
export function batchApprovalLine(result: PitchBatchApproval, names: Map<string, string>) {
  let line = 'Approved ' + pitchCount(result.summary.approved) + '.';
  if (!result.summary.approved) line = 'No pitch was approved.';
  const parts = [line];
  for (const item of result.skipped) {
    const name = names.get(item.pitchId ?? '') ?? 'One pitch';
    parts.push(name + ' stays a draft: ' + item.reason);
  }
  return parts.join(' ');
}

export function writingLine(writing: Pick<PitchWriting, 'state' | 'writerId' | 'error'>,
  writers: Pick<Writer, 'id' | 'name'>[]) {
  const name = writers.find(writer => writer.id === writing.writerId)?.name ?? 'The writing model';
  if (writing.state === 'queued') return name + ' starts on it in a moment.';
  if (writing.state === 'running') return name + ' is writing it. This takes a minute or two.';
  if (writing.state === 'done') return name + ' wrote this version. Read it before you approve it.';
  let line = 'The last attempt to write it failed.';
  if (writing.error) line += ' ' + writing.error;
  return line;
}

export function contactsLine(contacts: Pick<ProspectContacts, 'state' | 'contacts'>) {
  if (contacts.state === null) {
    return 'Pinler has not looked for contacts yet. It reads the page and its site\'s contact page, nothing else.';
  }
  if (contacts.state === 'gone') {
    return 'The page is gone, so it shows no contacts. Skip this pitch, or reach the site another way.';
  }
  if (contacts.state === 'unreadable') {
    return 'Pinler could not read the page. Read it again later, or find an address on the site yourself.';
  }
  if (!contacts.contacts.length) {
    return 'The page and its contact page show no address or author. Copy the pitch into the site\'s contact form.';
  }
  return null;
}

export function senderSavedLine(updated: number) {
  if (!updated) return 'Saved.';
  let verb = 'need';
  if (updated === 1) verb = 'needs';
  return 'Saved. ' + countOf(updated, 'open pitch', 'open pitches') + ' got the new footer and ' + verb
    + ' approving again.';
}

export function senderFields(settings: OutreachSenderSettings): SenderFields {
  const sender = settings.sender;
  if (!sender) return { name: '', company: '', postalAddress: '', optOut: settings.defaultOptOut };
  return { name: sender.name, company: sender.company ?? '', postalAddress: sender.postalAddress ?? '',
    optOut: sender.optOut ?? '' };
}

export function senderInput(fields: SenderFields): OutreachSender {
  return { name: fields.name.trim(), company: textOrNull(fields.company),
    postalAddress: textOrNull(fields.postalAddress), optOut: textOrNull(fields.optOut) };
}

function movedAction(pitch: Pick<Pitch, 'state' | 'prospect'>) {
  const name = pitchName(pitch);
  if (pitch.state === 'approved') return 'Approved the pitch for ' + name + '.';
  if (pitch.state === 'sent') return 'Marked the pitch for ' + name + ' as sent.';
  if (pitch.state === 'skipped') return 'Skipped the pitch for ' + name + '.';
  return 'The pitch for ' + name + ' is a draft again.';
}

// A pitch whose state changed leaves the list being shown, so the panel says where it went.
export function pitchMovedLine(pitch: Pick<Pitch, 'state' | 'prospect'>) {
  return movedAction(pitch) + ' It is under ' + pitchStateLabels[pitch.state] + ' now.';
}

export function handoffLine(handoff: Pick<PitchHandoff, 'to' | 'mailto'>) {
  if (!handoff.to) return 'The pitch has no address. Copy the text into the site\'s contact form or your mail app.';
  if (!handoff.mailto) return 'The text is too long to open in a mail app in one go. Copy it into a new e-mail instead.';
  return null;
}

// The record names the hand-off the person read, so a text approved meanwhile is never recorded as the one sent.
export function sentInput(handoff: Pick<PitchHandoff, 'contentHash'>, via: PitchSendRoute, note: string) {
  const input: PitchSentInput = { contentHash: handoff.contentHash, via };
  const trimmed = note.trim();
  if (trimmed) input.note = trimmed;
  return input;
}

// The subject on its own line first, so one paste carries the whole e-mail.
export function copyText(handoff: Pick<PitchHandoff, 'subject' | 'text'>) {
  return handoff.subject + '\n\n' + handoff.text;
}
