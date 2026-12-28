// SPDX-License-Identifier: Apache-2.0
// The pitches of a project: what each state, kind and check says, what an edit changes, and what a change did.
import type {
  ConnectionsProvider,
  ContactPoint,
  OutreachSender,
  OutreachSenderSettings,
  Pitch,
  PitchBatchApproval,
  PitchCheck,
  PitchHandoff,
  PitchKind,
  PitchOrigin,
  PitchSendRoute,
  PitchSentInput,
  PitchState,
  PitchUpdateInput,
  PitchWriting,
  ProspectContacts,
} from '@ever-pinler/runtime-api-client/api';
import { displayTime } from '@ever-pinler/runtime-strings';
import { text } from './texts/texts.ts';

export const pitchLimits = {
  subject: 200,
  body: 5000,
  recipientName: 120,
  senderName: 120,
  company: 120,
  postalAddress: 300,
  optOut: 300,
  skipReason: 300,
  note: 300,
};

export const pitchStates: readonly PitchState[] = ['draft', 'approved', 'sent', 'skipped'];
export const pitchStateOf = (value: string) => pitchStates.find((state) => state === value) ?? 'draft';
export const pitchStateLabel = (state: PitchState) => text(`pitchState.${state}`);

export const pitchKinds: readonly PitchKind[] = ['link-mention', 'add-to-list', 'update-cited-page', 'suggest-resource'];
export const pitchKindOf = (value: string) => pitchKinds.find((kind) => kind === value) ?? 'link-mention';
export const pitchKindLabel = (kind: PitchKind) => text(`kind.${kind}`);

export const sendRoutes: readonly PitchSendRoute[] = ['mail-app', 'copy', 'agent'];
export const sendRouteOf = (value: string) => sendRoutes.find((route) => route === value) ?? 'copy';
export const sendRouteLabel = (route: PitchSendRoute) => text(`route.${route}`);

export const contactLabel = (kind: ContactPoint['kind']) => text(`contact.${kind}`);
export const authorOf = (origin: PitchOrigin) => text(`author.${origin}`);

/** An address as a person reads it, without its scheme. */
export const shortAddress = (address: string) => address.replace(/^https?:\/\//, '');

/** A pitch by the page it is about: its title, or its address. */
export const pitchName = ({ prospect }: Pick<Pitch, 'prospect'>) => prospect.title || shortAddress(prospect.address);

/** The kind of a pitch, where it goes, and when it changed or went out. */
export function pitchLine(pitch: Pitch): string {
  const recipient = pitch.recipient ? text('toAddress', { address: pitch.recipient }) : text('noAddressYet');
  const when = pitch.sentAt ? text('sentAt', { time: displayTime(pitch.sentAt) }) : text('changedAt', { time: displayTime(pitch.updatedAt) });
  return [pitchKindLabel(pitch.kind), recipient, when].join(' · ');
}

/** What the editor holds: every field as typed, empty when the pitch has none. */
export interface PitchFields {
  kind: PitchKind;
  recipient: string;
  recipientName: string;
  targetUrl: string;
  subject: string;
  body: string;
}

export function fieldsOf(pitch: Pitch): PitchFields {
  return {
    kind: pitch.kind,
    recipient: pitch.recipient ?? '',
    recipientName: pitch.recipientName ?? '',
    targetUrl: pitch.targetUrl,
    subject: pitch.subject,
    body: pitch.body,
  };
}

const textOrNull = (typed: string) => typed.trim() || null;

export type PitchChanges = Omit<PitchUpdateInput, 'revision'>;

/**
 * The fields that differ from the saved pitch. An emptied recipient or greeting name is removed; the page to propose
 * cannot be.
 */
export function pitchChanges(pitch: Pitch, fields: PitchFields): PitchChanges {
  const changes: PitchChanges = {};
  if (fields.kind !== pitch.kind) changes.kind = fields.kind;
  const recipient = textOrNull(fields.recipient.toLowerCase());
  if (recipient !== pitch.recipient) changes.recipient = recipient;
  const recipientName = textOrNull(fields.recipientName);
  if (recipientName !== pitch.recipientName) changes.recipientName = recipientName;
  const targetUrl = fields.targetUrl.trim();
  if (targetUrl && targetUrl !== pitch.targetUrl) changes.targetUrl = targetUrl;
  if (fields.subject !== pitch.subject) changes.subject = fields.subject;
  if (fields.body !== pitch.body) changes.body = fields.body;
  return changes;
}

export const hasChanges = (changes: PitchChanges) => Object.keys(changes).length > 0;

export const blockingChecks = (checks: readonly PitchCheck[]) => checks.filter((check) => check.severity === 'blocking');

/** Why the approval waits, or nothing when the pitch can be approved as it is saved. */
export function approveHint(pitch: Pick<Pitch, 'checks'>, unsaved: boolean): string | undefined {
  if (unsaved) return text('saveFirst');
  const count = blockingChecks(pitch.checks).length;
  return count > 0 ? text('fixChecks', { count }) : undefined;
}

export function isBeingWritten(writing: Pick<PitchWriting, 'state'> | null | undefined): boolean {
  return writing?.state === 'queued' || writing?.state === 'running';
}

/** A draft can be approved with others once it has a text, nothing blocks it, and nothing is writing it. */
export function readyForBatch(pitch: Pick<Pitch, 'state' | 'approved' | 'body' | 'checks' | 'writing'>): boolean {
  const isWritten = pitch.body.trim().length > 0;
  const isClear = blockingChecks(pitch.checks).length === 0;
  return pitch.state === 'draft' && !pitch.approved && isWritten && isClear && !isBeingWritten(pitch.writing);
}

/** What approving several did, with each pitch it left as a draft and why. */
export function batchApprovalLine({ summary, skipped }: PitchBatchApproval, names: ReadonlyMap<string, string>): string {
  const approved = summary.approved > 0 ? text('approvedCount', { count: summary.approved }) : text('noneApproved');
  const left = skipped.map(({ pitchId, reason }) => {
    const name = names.get(pitchId ?? '') ?? text('onePitch');
    return text('staysDraft', { name, reason });
  });
  return [approved, ...left].join(' ');
}

/** The models that can write a pitch: the ones the workspace connected. */
export const connectedWriters = (providers: readonly ConnectionsProvider[]) =>
  providers.filter((provider) => provider.kind === 'writing' && provider.enabled && provider.configured);

export function writingLine(
  writing: Pick<PitchWriting, 'state' | 'writerId' | 'error'>,
  writers: readonly Pick<ConnectionsProvider, 'id' | 'name'>[],
): string {
  if (writing.state === 'failed') {
    return writing.error ? text('writingFailedBecause', { reason: writing.error }) : text('writingFailed');
  }
  const name = writers.find((writer) => writer.id === writing.writerId)?.name ?? text('theWritingModel');
  return text(`writing.${writing.state}`, { name });
}

/** Why no contact is listed and what to do instead, or nothing when some are. */
export function contactsLine({ state, contacts }: Pick<ProspectContacts, 'state' | 'contacts'>): string | undefined {
  if (state === null) return text('contacts.unknown');
  if (state !== 'found') return text(`contacts.${state}`);
  return contacts.length === 0 ? text('contacts.none') : undefined;
}

export interface SenderFields {
  name: string;
  company: string;
  postalAddress: string;
  optOut: string;
}

/** The form starts with the suggested opt-out line while no sender is saved. */
export function senderFields({ sender, defaultOptOut }: OutreachSenderSettings): SenderFields {
  if (!sender) return { name: '', company: '', postalAddress: '', optOut: defaultOptOut };
  return {
    name: sender.name,
    company: sender.company ?? '',
    postalAddress: sender.postalAddress ?? '',
    optOut: sender.optOut ?? '',
  };
}

export function senderInput(fields: SenderFields): OutreachSender {
  return {
    name: fields.name.trim(),
    company: textOrNull(fields.company),
    postalAddress: textOrNull(fields.postalAddress),
    optOut: textOrNull(fields.optOut),
  };
}

/** Saving the sender puts its lines on every open pitch, which then waits for approval again. */
export const senderSavedLine = (updated: number) => (updated > 0 ? text('senderSaved', { count: updated }) : text('saved'));

/** A pitch whose state changed leaves the list in view, so the panel says where it went. */
export function pitchMovedLine(pitch: Pick<Pitch, 'state' | 'prospect'>): string {
  return text(`pitchMoved.${pitch.state}`, { name: pitchName(pitch), state: pitchStateLabel(pitch.state) });
}

/** Why the approved text cannot open in a mail app, or nothing when it can. */
export function handoffLine({ to, mailto }: Pick<PitchHandoff, 'to' | 'mailto'>): string | undefined {
  if (!to) return text('handoffNoAddress');
  return mailto ? undefined : text('handoffTooLong');
}

/** The record names the text the person read, so one approved meanwhile is never recorded as the one that went out. */
export function sentInput({ contentHash }: Pick<PitchHandoff, 'contentHash'>, via: PitchSendRoute, typed: string): PitchSentInput {
  const note = typed.trim();
  return note ? { contentHash, via, note } : { contentHash, via };
}

/** The subject on its own line first, so one paste carries the whole e-mail. */
export const copyText = ({ subject, text: body }: Pick<PitchHandoff, 'subject' | 'text'>) => `${subject}\n\n${body}`;

/** When a pitch went out, how, and what the person noted about it. */
export function wentOutLine(pitch: Pitch): string {
  const time = displayTime(pitch.sentAt);
  const sent = pitch.sentVia ? text('wentOutVia', { time, route: sendRouteLabel(pitch.sentVia).toLowerCase() }) : text('wentOut', { time });
  return pitch.sentNote ? `${sent} ${pitch.sentNote}` : sent;
}
