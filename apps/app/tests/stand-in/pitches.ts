// SPDX-License-Identifier: Apache-2.0
// The pitches of the stand-in with their contacts, their sender and the threads they opened, worked out in short as the
// server does. Nothing is sent and no page is read: an address with a made-up article is read from its words here.
import { createHash } from 'node:crypto';
import type {
  ContactPoint,
  FollowUpSettings,
  OutreachReply,
  OutreachReplyRequest,
  OutreachReportLine,
  OutreachSender,
  OutreachThread,
  OutreachThreadState,
  OutreachThreadUpdateInput,
  Pitch,
  PitchCheck,
  PitchHandoff,
  PitchPurpose,
  PitchSentInput,
  PitchState,
  PitchUpdateInput,
  Prospect,
  ProspectContacts,
} from '@ever-pinler/runtime-api-client/api';

interface Found {
  status: number;
  value: unknown;
}

interface KeptThread extends OutreachThread {
  replies: OutreachReply[];
}

export interface Pitching {
  sender: OutreachSender | null;
  followUps: FollowUpSettings;
  contacts: Record<string, ProspectContacts>;
  pitches: Pitch[];
  threads: KeptThread[];
}

/** What the pitches of a project are worked out from. */
export interface PitchProject {
  domain: string;
  prospects: Prospect[];
  pitching: Pitching;
}

export const emptyPitching = (): Pitching => ({
  sender: null,
  followUps: { days: 5, limit: 2 },
  contacts: {},
  pitches: [],
  threads: [],
});

const now = '2026-12-20T09:30:00.000Z';
const defaultOptOut = 'If you would rather not hear from me about this, reply and I will not write again.';

const ok = (value: unknown): Found => ({ status: 200, value });
const conflict = (message: string): Found => ({ status: 409, value: { status: 409, code: 'pitch_conflict', message } });
const missing = (message: string): Found => ({ status: 404, value: { status: 404, code: 'not_found', message } });

let made = 0;

/** An identifier in the form of the server's, apart from the ones of the prospects. */
function nextId() {
  made += 1;
  return `00000000-0000-4000-9000-${String(made).padStart(12, '0')}`;
}

// ---- The made-up article

const article = {
  path: '/salon-guides/best-booking-apps',
  title: 'The 9 best salon booking apps',
  text: 'The 9 best salon booking apps\n\nBy Dana Reyes\n\nWe tested each app with a small salon team for a week.',
};

const articleAt = (address: string) => (new URL(address).pathname === article.path ? article : undefined);
export const titleOfPage = (address: string) => articleAt(address)?.title ?? null;
const textOfPage = (address: string) => articleAt(address)?.text ?? 'A list of booking tools for salons.';

function contactsOf({ address, host }: Prospect): ContactPoint[] {
  if (!articleAt(address)) return [];
  const contact = `https://${host}/contact`;
  return [
    { kind: 'author', value: 'Dana Reyes', label: null, page: address, role: false },
    { kind: 'email', value: `dana@${host}`, label: 'Dana', page: address, role: false },
    { kind: 'email', value: `editor@${host}`, label: null, page: contact, role: true },
    { kind: 'email', value: `news@${host}`, label: 'Send us news', page: contact, role: true },
    { kind: 'contact-page', value: contact, label: 'Contact', page: address, role: false },
  ];
}

export function answerContacts(kept: PitchProject, prospectId: string, isRefresh: boolean): Found {
  const prospect = kept.prospects.find(({ id }) => id === prospectId);
  if (!prospect) return missing('This prospect is not in this project.');
  const { contacts } = kept.pitching;
  if (isRefresh) contacts[prospectId] = { prospectId, state: 'found', checkedAt: now, contacts: contactsOf(prospect) };
  return ok(contacts[prospectId] ?? { prospectId, state: null, checkedAt: null, contacts: [] });
}

// ---- The text of a pitch, its footer and its checks

const words = (text: string) => text.toLowerCase().split(/[^\p{L}\p{N}]+/u).filter(Boolean).join(' ');

function footerOf(sender: OutreachSender | null) {
  if (!sender) return '';
  const signature = sender.company ? `${sender.name}, ${sender.company}` : sender.name;
  return [signature, sender.postalAddress, sender.optOut].filter(Boolean).join('\n');
}

interface PitchVersion {
  pitchId: string;
  contentHash: string;
}

const blocks = (code: PitchCheck['code'], message: string): PitchCheck => ({ code, severity: 'blocking', message });
const warns = (code: PitchCheck['code'], message: string): PitchCheck => ({ code, severity: 'warning', message });

function quoteChecks({ body, prospect }: Pitch): PitchCheck[] {
  const quotes = [...body.matchAll(/"([^"]+)"/g)].map(([, quote = '']) => quote);
  const absent = quotes.filter((quote) => !words(textOfPage(prospect.address)).includes(words(quote)));
  return absent.map((quote) =>
    blocks('quote-not-on-page', `This quote is not on the page: "${quote}". Quote the page word for word or rephrase it.`),
  );
}

function checksOf({ domain, pitching }: PitchProject, pitch: Pitch): PitchCheck[] {
  const { sender } = pitching;
  const found = quoteChecks(pitch);
  if (!pitch.subject.trim()) found.unshift(blocks('missing-subject', 'Write a subject line.'));
  if (!pitch.body.trim()) found.unshift(blocks('missing-body', 'Write the pitch.'));
  if (pitch.purpose === 'pitch' && !pitch.body.includes(domain)) {
    found.push(blocks('no-own-link', `The pitch links none of your pages. Add the page you propose: ${pitch.targetUrl}`));
  }
  if (!sender) found.push(blocks('missing-sender', 'Say who the pitch is from under Sender before approving it.'));
  if (!pitch.recipient) {
    found.push(warns('no-recipient', "No address to send to. Copy the pitch and use the site's contact page or form."));
  }
  return found;
}

/** Works out what follows from the text of a pitch. */
function settle(kept: PitchProject, pitch: Pitch): Pitch {
  const text = [pitch.recipient, pitch.subject, pitch.body, pitch.footer, pitch.targetUrl];
  pitch.contentHash = createHash('sha256').update(JSON.stringify(text)).digest('hex');
  pitch.checks = checksOf(kept, pitch);
  return pitch;
}

function newPitch(kept: PitchProject, prospect: Prospect, change: Partial<Pitch> = {}): Pitch {
  const { address, host, title } = prospect;
  return settle(kept, {
    id: nextId(),
    prospectId: prospect.id,
    prospect: { address, host, title },
    kind: 'add-to-list',
    state: 'draft',
    recipient: null,
    recipientName: null,
    targetUrl: `https://${kept.domain}/`,
    subject: '',
    body: '',
    footer: footerOf(kept.pitching.sender),
    consentRegion: null,
    checks: [],
    contentHash: '',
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
    createdAt: now,
    updatedAt: now,
    ...change,
  });
}

const isOpen = ({ state }: Pitch) => state === 'draft' || state === 'approved';

function reopen(kept: PitchProject, pitch: Pitch) {
  Object.assign(pitch, { state: 'draft', approved: false, approvedAt: null, updatedAt: now });
  pitch.revision += 1;
  settle(kept, pitch);
}

// ---- What a person does with a pitch

function preparePitch(kept: PitchProject, prospectId: string): Found {
  const prospect = kept.prospects.find(({ id }) => id === prospectId);
  if (prospect?.state !== 'shortlisted') return conflict('Shortlist this prospect first. Pitches go only to pages you chose.');
  const { pitches } = kept.pitching;
  const open = pitches.find((pitch) => pitch.prospectId === prospectId && isOpen(pitch));
  if (open) return ok(open);
  const pitch = newPitch(kept, prospect);
  pitches.unshift(pitch);
  return ok(pitch);
}

function updatePitch(kept: PitchProject, pitch: Pitch, { revision, ...change }: PitchUpdateInput): Found {
  if (revision !== pitch.revision) return conflict(`The pitch changed since revision ${revision}. Read it again.`);
  Object.assign(pitch, change, { origin: 'person' });
  reopen(kept, pitch);
  return ok(pitch);
}

const changedSinceRead = 'The pitch changed since you read it. Read it again and approve what you read.';

/** Why a version cannot be approved, or nothing when it is approved now. */
function approve(pitch: Pitch, contentHash: string): string | undefined {
  if (contentHash !== pitch.contentHash) return changedSinceRead;
  const held = pitch.checks.filter(({ severity }) => severity === 'blocking');
  if (held.length > 0) return `Fix these first: ${held.map(({ message }) => message).join(' ')}`;
  Object.assign(pitch, { state: 'approved', approved: true, approvedAt: now, updatedAt: now });
  return undefined;
}

function approveSeveral({ pitching }: PitchProject, versions: readonly PitchVersion[]): Found {
  const approved: Pitch[] = [];
  const skipped = versions.flatMap(({ pitchId, contentHash }, index) => {
    const pitch = pitching.pitches.find(({ id }) => id === pitchId);
    const reason = pitch ? approve(pitch, contentHash) : 'This pitch is not in this project.';
    if (pitch && !reason) approved.push(pitch);
    return reason ? [{ index, pitchId, reason }] : [];
  });
  return ok({ approved, skipped, summary: { approved: approved.length, skipped: skipped.length } });
}

/** The most characters of an address that a mail app takes. */
const longestMailto = 1800;

function handoffOf(pitch: Pitch): Found {
  if (!pitch.approved) return conflict('Approve the pitch first. The hand-off gives only approved text.');
  const text = pitch.footer ? `${pitch.body.trim()}\n\n${pitch.footer}` : pitch.body.trim();
  const mailto = `mailto:${pitch.recipient}?subject=${encodeURIComponent(pitch.subject)}&body=${encodeURIComponent(text)}`;
  const handoff: PitchHandoff = {
    pitchId: pitch.id,
    state: pitch.state === 'sent' ? 'sent' : 'approved',
    contentHash: pitch.contentHash,
    to: pitch.recipient,
    subject: pitch.subject,
    text,
    mailto: pitch.recipient && mailto.length <= longestMailto ? mailto : null,
  };
  return ok(handoff);
}

function openThread(kept: PitchProject, pitch: Pitch): KeptThread {
  const thread: KeptThread = {
    id: nextId(),
    prospectId: pitch.prospectId,
    prospect: pitch.prospect,
    openingPitchId: pitch.id,
    recipient: pitch.recipient,
    recipientName: pitch.recipientName,
    subject: pitch.subject,
    targetUrl: pitch.targetUrl,
    state: 'sent',
    reasons: [],
    followUpsSent: 0,
    followUpDue: false,
    followUpDueAt: null,
    readsAsNoAnswer: false,
    lastOutgoingAt: now,
    lastIncomingAt: null,
    note: null,
    placementUrl: null,
    placementCheckedAt: null,
    placementProblem: null,
    revision: 1,
    createdAt: now,
    updatedAt: now,
    replies: [],
  };
  kept.pitching.threads.unshift(thread);
  return thread;
}

function recordSent(kept: PitchProject, pitch: Pitch, { contentHash, via, note }: PitchSentInput): Found {
  if (!pitch.approved) return conflict('Approve the pitch before you record it as sent.');
  if (contentHash !== pitch.contentHash) {
    return conflict('The approved text is not the version you name. Read the hand-off again and record only the text you sent.');
  }
  if (pitch.state === 'sent') return ok(pitch);
  const thread = kept.pitching.threads.find(({ id }) => id === pitch.threadId) ?? openThread(kept, pitch);
  if (pitch.purpose === 'follow-up') thread.followUpsSent += 1;
  Object.assign(thread, { state: 'sent', lastOutgoingAt: now });
  Object.assign(pitch, { state: 'sent', sentAt: now, sentVia: via, sentNote: note ?? null, threadId: thread.id, updatedAt: now });
  return ok(pitch);
}

function writeWith(pitch: Pitch, writerId: string): Found {
  const nothing = { error: null, model: null, inputTokens: null, outputTokens: null, startedAt: null, finishedAt: null };
  pitch.writing = { ...nothing, state: 'queued', writerId, requestedAt: now };
  return ok(pitch);
}

/** Each read finds the writing one step further. The key of a model called "refused" is turned away by its service. */
function writeOn(kept: PitchProject, pitch: Pitch) {
  const { writing } = pitch;
  if (writing?.state === 'queued') writing.state = 'running';
  else if (writing?.state === 'running' && writing.writerId?.includes('refused')) {
    Object.assign(writing, { state: 'failed', error: 'The key was refused. Check it under Providers.', finishedAt: now });
  } else if (writing?.state === 'running') {
    Object.assign(writing, { state: 'done', finishedAt: now });
    const body = `Hi,\n\nYou wrote "We tested each app with a small salon team" and we built ours for one: ${pitch.targetUrl}\n\nWould you add it?`;
    Object.assign(pitch, { subject: 'One more app for your list', body, origin: 'pinler' });
    reopen(kept, pitch);
  }
}

function readPitch(kept: PitchProject, pitch: Pitch): Found {
  writeOn(kept, pitch);
  const pageText = pitch.pageRead ? textOfPage(pitch.prospect.address) : null;
  return ok({ ...pitch, pageText, siteWrittenAt: siteWrittenAt(kept.pitching, pitch) });
}

function skipPitch(pitch: Pitch, skipReason: string): Found {
  Object.assign(pitch, { state: 'skipped', approved: false, skipReason, updatedAt: now });
  return ok(pitch);
}

function answerPitch(kept: PitchProject, pitch: Pitch, method: string, step: string, body: unknown): Found {
  if (step === 'handoff') return handoffOf(pitch);
  if (step === 'write') return writeWith(pitch, (body as { writerId: string }).writerId);
  if (step === 'skip') return skipPitch(pitch, (body as { reason: string }).reason);
  if (step === 'sent') return recordSent(kept, pitch, body as PitchSentInput);
  if (step === 'approve') {
    const refused = approve(pitch, (body as PitchVersion).contentHash);
    return refused ? conflict(refused) : ok(pitch);
  }
  return method === 'PATCH' ? updatePitch(kept, pitch, body as PitchUpdateInput) : readPitch(kept, pitch);
}

function pageOf<Item>(items: readonly Item[], query: URLSearchParams) {
  const limit = Number(query.get('limit') ?? 20);
  const offset = Number(query.get('offset') ?? 0);
  return { items: items.slice(offset, offset + limit), total: items.length, limit, offset };
}

/** When the site of a first pitch got its last message, the pitch itself left out. */
function siteWrittenAt({ pitches }: Pitching, pitch: Pitch) {
  if (pitch.purpose !== 'pitch') return undefined;
  return pitches.find((other) => other !== pitch && other.prospect.host === pitch.prospect.host && other.sentAt !== null)?.sentAt ?? undefined;
}

function listPitches({ pitching }: PitchProject, query: URLSearchParams): Found {
  const state = query.get('state') ?? 'draft';
  const { items, ...paging } = pageOf(pitching.pitches.filter((pitch) => pitch.state === state), query);
  const count = (wanted: PitchState) => pitching.pitches.filter((pitch) => pitch.state === wanted).length;
  const counts = { draft: count('draft'), approved: count('approved'), sent: count('sent'), skipped: count('skipped') };
  return ok({ pitches: items.map((pitch) => ({ ...pitch, siteWrittenAt: siteWrittenAt(pitching, pitch) })), counts, ...paging });
}

export function answerPitches(kept: PitchProject, method: string, rest: string, query: URLSearchParams, body: unknown): Found {
  if (!rest && method === 'GET') return listPitches(kept, query);
  if (!rest) return preparePitch(kept, (body as { prospectId: string }).prospectId);
  if (rest === 'approve') return approveSeveral(kept, (body as { pitches: PitchVersion[] }).pitches);
  const [id, step = ''] = rest.split('/');
  const pitch = kept.pitching.pitches.find((one) => one.id === id);
  return pitch ? answerPitch(kept, pitch, method, step, body) : missing('This pitch is not in this project.');
}

// ---- The sender and the follow-ups

function saveSender(kept: PitchProject, sender: OutreachSender): Found {
  kept.pitching.sender = sender;
  const open = kept.pitching.pitches.filter(isOpen);
  for (const pitch of open) {
    pitch.footer = footerOf(sender);
    reopen(kept, pitch);
  }
  return ok({ sender, defaultOptOut, pitchesUpdated: open.length });
}

const day = 86_400_000;

/** A thread with what follows from its last message. */
function viewOf({ pitching }: PitchProject, { replies: _replies, ...thread }: KeptThread): OutreachThread {
  const { days, limit } = pitching.followUps;
  const waits = thread.state === 'sent' && thread.lastOutgoingAt !== null;
  const dueAt = new Date(Date.parse(thread.lastOutgoingAt ?? now) + days * day).toISOString();
  const mayFollow = waits && thread.followUpsSent < limit;
  const isPast = dueAt <= now;
  return {
    ...thread,
    followUpDueAt: mayFollow ? dueAt : null,
    followUpDue: mayFollow && isPast,
    readsAsNoAnswer: waits && !mayFollow && thread.followUpsSent > 0 && isPast,
  };
}

const detailOf = (kept: PitchProject, thread: KeptThread) => ({
  ...viewOf(kept, thread),
  replies: thread.replies,
  messages: kept.pitching.pitches.filter(({ threadId }) => threadId === thread.id),
});

// ---- The threads

/** What a reply asks for that only a person can decide. */
function requestsOf(text: string): OutreachReplyRequest[] {
  const [price] = /[$€£]\s?\d+/.exec(text) ?? [];
  return price ? [{ kind: 'price', found: price, message: `It names a price or a fee ("${price}").` }] : [];
}

function recordReply(kept: PitchProject, thread: KeptThread, text: string): Found {
  const requests = requestsOf(text);
  thread.replies.push({ id: nextId(), threadId: thread.id, text, receivedAt: now, origin: 'person', requests, createdAt: now });
  Object.assign(thread, { state: requests.length > 0 ? 'needs-you' : 'replied', reasons: requests, lastIncomingAt: now });
  thread.revision += 1;
  return ok(detailOf(kept, thread));
}

function updateThread(kept: PitchProject, thread: KeptThread, { revision, ...change }: OutreachThreadUpdateInput): Found {
  if (revision !== thread.revision) return conflict(`The thread changed since revision ${revision}. Read it again.`);
  Object.assign(thread, change, 'placementUrl' in change ? { placementCheckedAt: null, placementProblem: null } : {});
  thread.revision += 1;
  return ok(detailOf(kept, thread));
}

function messageIn(kept: PitchProject, thread: KeptThread, purpose: PitchPurpose): Found {
  const { pitches } = kept.pitching;
  const open = pitches.find((pitch) => pitch.prospectId === thread.prospectId && isOpen(pitch));
  if (open && open.threadId !== thread.id) return conflict('Finish the open message to this prospect first: send it, or skip it.');
  if (open) return ok(open);
  const prospect = kept.prospects.find(({ id }) => id === thread.prospectId);
  if (!prospect) return missing('This prospect is not in this project.');
  const { recipient, recipientName, targetUrl } = thread;
  const subject = thread.subject.startsWith('Re: ') ? thread.subject : `Re: ${thread.subject}`;
  const pitch = newPitch(kept, prospect, { recipient, recipientName, targetUrl, subject, purpose, threadId: thread.id });
  pitches.unshift(pitch);
  return ok(pitch);
}

function redirect(kept: PitchProject, thread: KeptThread, recipient: string): Found {
  const { pitches } = kept.pitching;
  if (pitches.some((pitch) => pitch.prospectId === thread.prospectId && isOpen(pitch))) {
    return conflict('Finish the open message to this prospect first: send it, or skip it.');
  }
  const prospect = kept.prospects.find(({ id }) => id === thread.prospectId);
  if (!prospect) return missing('This prospect is not in this project.');
  thread.state = 'redirected';
  const pitch = newPitch(kept, prospect, { recipient });
  pitches.unshift(pitch);
  return ok(pitch);
}

/** Reads the page of a mention. An address that says so names the product or is gone. */
function checkPlacement(kept: PitchProject, thread: KeptThread, product: string | undefined): Found {
  if (!product) return conflict('This project has no product profile yet.');
  const { pathname } = new URL(thread.placementUrl ?? `https://${kept.domain}/`);
  const isThere = pathname.includes('names-you');
  const problem = pathname.includes('gone') ? 'The page is gone.' : `The page does not mention ${product}.`;
  if (isThere) thread.state = 'live';
  else if (thread.state === 'live') thread.state = 'removed';
  Object.assign(thread, { placementCheckedAt: now, placementProblem: isThere ? null : problem });
  thread.revision += 1;
  return ok(detailOf(kept, thread));
}

const threadStates = ['sent', 'replied', 'needs-you', 'agreed', 'live', 'removed', 'declined', 'no-answer', 'redirected'] as const;

function listThreads(kept: PitchProject, query: URLSearchParams): Found {
  const views = kept.pitching.threads.map((thread) => viewOf(kept, thread));
  const count = (wanted: OutreachThreadState) => views.filter(({ state }) => state === wanted).length;
  const { items, ...paging } = pageOf(views, query);
  const counts = Object.fromEntries(threadStates.map((state) => [state, count(state)]));
  return ok({ threads: items, counts, followUpsDue: views.filter(({ followUpDue }) => followUpDue).length, ...paging });
}

function reportOf({ pitching }: PitchProject, query: URLSearchParams): Found {
  const lines = pitching.threads.toReversed().map(
    (thread): OutreachReportLine => ({
      threadId: thread.id,
      prospectId: thread.prospectId,
      page: thread.prospect.address,
      host: thread.prospect.host,
      title: thread.prospect.title,
      recipient: thread.recipient,
      state: thread.state,
      sentAt: thread.createdAt,
      followUpsSent: thread.followUpsSent,
      lastReplyAt: thread.lastIncomingAt,
      placementUrl: thread.placementUrl,
      placementCheckedAt: thread.placementCheckedAt,
      placementProblem: thread.placementProblem,
      updatedAt: thread.updatedAt,
    }),
  );
  return ok(pageOf(lines, query).items);
}

interface Asked {
  method: string;
  rest: string;
  query: URLSearchParams;
  body: unknown;
  /** The name of the product, once the project has a profile. */
  product: string | undefined;
}

function answerThread(kept: PitchProject, thread: KeptThread, step: string, { method, body, product }: Asked): Found {
  if (step === 'replies') return recordReply(kept, thread, (body as { text: string }).text);
  if (step === 'follow-up') return messageIn(kept, thread, 'follow-up');
  if (step === 'reply-draft') return messageIn(kept, thread, 'answer');
  if (step === 'redirect') return redirect(kept, thread, (body as { recipient: string }).recipient);
  if (step === 'check') return checkPlacement(kept, thread, product);
  return method === 'PATCH' ? updateThread(kept, thread, body as OutreachThreadUpdateInput) : ok(detailOf(kept, thread));
}

/** The sender, the settings of follow-ups, the report and the threads. */
export function answerThreads(kept: PitchProject, asked: Asked): Found {
  const { method, rest, query, body } = asked;
  const { pitching } = kept;
  if (rest === 'sender') return method === 'PUT' ? saveSender(kept, body as OutreachSender) : ok({ sender: pitching.sender, defaultOptOut });
  if (rest === 'follow-up-settings') {
    if (method === 'PUT') pitching.followUps = body as FollowUpSettings;
    return ok(pitching.followUps);
  }
  if (rest === 'report') return reportOf(kept, query);
  if (!rest) return listThreads(kept, query);
  const [id, step = ''] = rest.split('/');
  const thread = pitching.threads.find((one) => one.id === id);
  return thread ? answerThread(kept, thread, step, asked) : missing('This thread is not in this project.');
}

// ---- A made-up situation

/** Pitches in every state, with threads that wait, ask for money and carry the mention. `prospect` makes the page of each. */
export function withPitches(kept: PitchProject, prospect: (address: string, title: string) => Prospect) {
  const { pitching } = kept;
  pitching.sender = { name: 'Marie Laurent', company: 'Harbor Menu', postalAddress: '1 Example Street, Springfield', optOut: defaultOptOut };
  const link = `https://${kept.domain}/`;
  const body = `Hi Dana,\n\nYou wrote "We tested each app with a small salon team" and ours was built for that team: ${link}\n\nWould you add it to the list?`;
  const add = (host: string, title: string, change: Partial<Pitch>) => {
    const page = prospect(`https://${host}${article.path}`, title);
    kept.prospects.push(page);
    const pitch = newPitch(kept, page, { recipient: `editor@${host}`, subject: 'A tenth app for your list', body, revision: 3, ...change });
    pitching.pitches.push(pitch);
    return pitch;
  };
  const send = (host: string, title: string, sentAt: string) => {
    const pitch = add(host, title, { approved: true, approvedAt: sentAt, state: 'approved' });
    recordSent(kept, pitch, { contentHash: pitch.contentHash, via: 'mail-app' });
    pitch.sentAt = sentAt;
    const [thread] = pitching.threads;
    return Object.assign(thread ?? openThread(kept, pitch), { lastOutgoingAt: sentAt, createdAt: sentAt });
  };
  add('reviews.example.org', 'The 9 best salon booking apps', { recipientName: 'Dana' });
  add('guides.example.net', 'How to choose a booking app', {});
  add('news.example.org', 'Salon software news', { subject: '', body: 'You wrote "nobody tested these apps".', recipient: null, revision: 2 });
  add('lists.example.org', 'Tools for a small salon', { state: 'approved', approved: true, approvedAt: now });
  add('old.example.org', 'Booking tools of last year', { state: 'skipped', skipReason: 'They stopped updating the list' });
  send('weekly.example.org', 'The salon weekly', '2026-12-10T10:00:00.000Z');
  recordReply(kept, send('paid.example.org', 'The booking directory', '2026-12-16T10:00:00.000Z'), 'Happy to list it for a $50 fee.');
  const placementUrl = 'https://magazine.example.org/names-you';
  Object.assign(send('magazine.example.org', 'Salon magazine', '2026-12-08T10:00:00.000Z'), {
    state: 'live',
    placementUrl,
    placementCheckedAt: now,
    lastIncomingAt: '2026-12-09T10:00:00.000Z',
  });
}
