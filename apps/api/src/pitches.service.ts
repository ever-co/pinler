import { BadRequestException, ConflictException, HttpException, Inject, Injectable, NotFoundException,
  type BeforeApplicationShutdown, type OnApplicationBootstrap } from '@nestjs/common';
import { and, asc, count, desc, eq, inArray, isNull, lt, ne, sql, type SQL } from 'drizzle-orm';
import { contactPoints, matchesHost, runWriter, visibleText, type ContactPoint, type WriterReply }
  from '@ever-pinler/providers';
import { UnreadableReply } from './article-prompt.js';
import { productTerms } from './buyer-questions.service.js';
import { ConnectionsService } from './connections.service.js';
import { ResearchDatabase } from './database.js';
import type { ApprovePitchDto, ApprovePitchesDto, OutreachSenderDto, PitchDraftDto, PitchSentDto, PreparePitchDto, SkipPitchDto,
  UpdatePitchDto, WritePitchDto } from './dto.js';
import { ListingReader } from './listing-reader.js';
import { outreachChecks, quoteSource, threadNextStep, type PitchPurpose } from './outreach.js';
import { recordDraft } from './outreach-notices.js';
import { cancelQueuedWrite, skippedBeforeWriting } from './pitch-closing.js';
import { pitchFromReply, pitchPrompt, pitchSchema, type PitchBrief } from './pitch-prompt.js';
import {
  batchApproval, blockingPitchChecks, consentRegion, defaultOptOut, defaultPitchKind, defaultRecipient, footerText, openPitchStates,
  pageLanguageTag, pitchHandoff, pitchHash, pitchLimits, pitchRefusal, pitchStates, type ConsentRegion,
  type OutreachSender,
  type PitchContext, type PitchDraft, type PitchKind, type PitchOrigin, type PitchState,
} from './pitches.js';
import { ProductProfilesService } from './product-profiles.service.js';
import { QueueWorker } from './queue-worker.js';
import { ResearchService, type Page } from './research.service.js';
import { mentionPitches, mentionProspects, outreachReplies, outreachSettings, outreachThreads, projects }
  from './schema.js';

type PitchRow = typeof mentionPitches.$inferSelect;
type NewPitchRow = typeof mentionPitches.$inferInsert;
type ProspectRow = typeof mentionProspects.$inferSelect;
type SettingsRow = typeof outreachSettings.$inferSelect;
type Database = ResearchDatabase['db'];
type Transaction = Parameters<Parameters<Database['transaction']>[0]>[0];
type Project = Awaited<ReturnType<ResearchService['project']>>;
type Profile = Awaited<ReturnType<ProductProfilesService['find']>>;
type ProspectLabel = Pick<ProspectRow, 'address' | 'host' | 'title'>;
type QuotedRow = Pick<PitchRow, 'pageText' | 'purpose' | 'threadId'>;
interface ClaimedPitch { pitch: PitchRow; tenant: string }

// A message opened inside a thread, or a fresh pitch to the new address a reply gave.
export interface ThreadDraft {
  purpose: PitchPurpose;
  threadId: string | null;
  kind: PitchKind;
  recipient: string | null;
  recipientName: string | null;
  targetUrl: string;
  subject: string;
  pageText: string | null;
  consentRegion: ConsentRegion | null;
}

export const needsYouMessage = 'This reply asks for something only you can decide. Answer it yourself from your mail '
  + 'app.';
const noReplyYet = 'Paste their reply in the thread first, so the answer has something to answer.';

// The fields a person, an agent or the model can change. The footer follows the saved sender.
interface PitchFields {
  kind: PitchKind;
  recipient: string | null;
  recipientName: string | null;
  targetUrl: string;
  subject: string;
  body: string;
  footer: string;
}

const writingMaxTokens = 4000;
const writingTimeout = 5 * 60_000;
const parallelJobs = 2;
const interrupted = 'Writing was interrupted. Check the model usage on your account before asking again.';
const restarted = 'Writing stopped when Pinler restarted. Ask again.';
const unexpected = 'Pinler could not finish this pitch. Try again.';
const stale = 'The pitch changed meanwhile. Read it again.';
const reapprove = 'The pitch changed after it was approved. Read it again and approve what you read.';
const shortlistFirst = 'Shortlist this prospect first. Pitches go only to pages you chose.';
const approvedBeforeWriting = 'The pitch was approved before writing started, so nothing was written.';

function iso(value: Date | null) {
  if (!value) return null;
  return value.toISOString();
}

function writingView(row: PitchRow) {
  if (!row.writeState) return null;
  return { state: row.writeState, writerId: row.writerId, error: row.writeError, model: row.writeModel,
    inputTokens: row.writeInputTokens, outputTokens: row.writeOutputTokens, requestedAt: iso(row.writeRequestedAt),
    startedAt: iso(row.writeStartedAt), finishedAt: iso(row.writeFinishedAt) };
}

export function pitchView(row: PitchRow, prospect: ProspectLabel) {
  const approved = row.approvedHash !== null && row.approvedHash === row.contentHash;
  return { id: row.id, prospectId: row.prospectId,
    prospect: { address: prospect.address, host: prospect.host, title: prospect.title },
    kind: row.kind, state: row.state, recipient: row.recipient, recipientName: row.recipientName,
    targetUrl: row.targetUrl, subject: row.subject, body: row.body, footer: row.footer,
    consentRegion: row.consentRegion ?? null, checks: row.checks, contentHash: row.contentHash, approved,
    approvedAt: iso(row.approvedAt), revision: row.revision, origin: row.origin, writing: writingView(row),
    sentAt: iso(row.sentAt), sentVia: row.sentVia, sentNote: row.sentNote, skipReason: row.skipReason,
    pageRead: row.pageText !== null, threadId: row.threadId, purpose: row.purpose,
    createdAt: row.createdAt.toISOString(), updatedAt: row.updatedAt.toISOString() };
}

function contactsView(row: ProspectRow) {
  return { prospectId: row.id, state: row.contactsState ?? null, checkedAt: iso(row.contactsCheckedAt),
    contacts: row.contacts ?? [] };
}

function senderView(row: SettingsRow | undefined) {
  return { sender: row?.sender ?? null, defaultOptOut };
}

function draftOf(fields: Pick<PitchRow, 'recipient' | 'subject' | 'body' | 'footer' | 'targetUrl'>): PitchDraft {
  return { to: fields.recipient, subject: fields.subject, body: fields.body, footer: fields.footer,
    targetUrl: fields.targetUrl };
}

function fieldsOf(row: PitchRow): PitchFields {
  return { kind: row.kind, recipient: row.recipient, recipientName: row.recipientName, targetUrl: row.targetUrl,
    subject: row.subject, body: row.body, footer: row.footer };
}

function profileText(profile: Profile) {
  if (!profile) return '';
  return [profile.summary, profile.description, JSON.stringify(profile.facts ?? {})].join('\n');
}

function kept<T>(value: T | undefined, current: T): T {
  if (value === undefined) return current;
  return value;
}

function lowerOrNull(value: string | null) {
  if (value === null) return null;
  return value.toLowerCase();
}

function mergeContacts(first: ContactPoint[], more: ContactPoint[]) {
  const seen = new Set(first.map(point => point.kind + ' ' + point.value.toLowerCase()));
  const added = more.filter(point => !seen.has(point.kind + ' ' + point.value.toLowerCase()));
  return [...first, ...added];
}

function isOpen(row: PitchRow) {
  return openPitchStates.includes(row.state);
}

function closedMessage(row: PitchRow) {
  return 'This pitch was ' + row.state + '. Prepare a new one for the prospect to write another.';
}

// A follow-up or an answer keeps the thread's subject, whatever the model proposed.
function writtenSubject(current: PitchRow, proposed: string) {
  const keepsSubject = current.purpose !== 'pitch' && current.subject.trim() !== '';
  if (keepsSubject) return current.subject;
  return proposed;
}

function failureMessage(error: unknown, stage: 'model' | 'save') {
  if (error instanceof UnreadableReply) return error.message;
  if (error instanceof HttpException) return error.message;
  // Writer plugins report plain sentences a person can act on.
  if (stage === 'model' && error instanceof Error && error.message) return error.message;
  return unexpected;
}

@Injectable()
export class PitchesService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(ProductProfilesService) private readonly profiles: ProductProfilesService,
    @Inject(ConnectionsService) private readonly connections: ConnectionsService,
    @Inject(ListingReader) private readonly reader: ListingReader) {}

  private get db() {
    return this.storage.db;
  }

  private async prospect(projectId: string, id: string) {
    const [row] = await this.db.select().from(mentionProspects)
      .where(and(eq(mentionProspects.projectId, projectId), eq(mentionProspects.id, id)));
    if (!row) throw new NotFoundException('This prospect is not in this project.');
    return row;
  }

  private async pitch(projectId: string, id: string) {
    const [row] = await this.db.select().from(mentionPitches)
      .where(and(eq(mentionPitches.projectId, projectId), eq(mentionPitches.id, id)));
    if (!row) throw new NotFoundException('This pitch is not in this project.');
    return row;
  }

  private async openPitch(prospectId: string) {
    const [row] = await this.db.select().from(mentionPitches)
      .where(and(eq(mentionPitches.prospectId, prospectId), inArray(mentionPitches.state, openPitchStates)));
    return row;
  }

  private async senderOf(projectId: string) {
    const [row] = await this.db.select().from(outreachSettings).where(eq(outreachSettings.projectId, projectId));
    return row?.sender ?? null;
  }

  // An answer may quote the replies it answers as well as the page. Inside a transaction, read with it.
  private async quoteText(row: QuotedRow, db: Database = this.db) {
    const answer = row.purpose === 'answer';
    if (!answer || !row.threadId) return row.pageText;
    const replies = await db.select({ text: outreachReplies.text }).from(outreachReplies)
      .where(eq(outreachReplies.threadId, row.threadId));
    return quoteSource(row.purpose, row.pageText, replies.map(reply => reply.text));
  }

  private async refuseUnpitchable(prospect: ProspectRow) {
    const [settings] = await this.db.select({ blockedDomains: outreachSettings.blockedDomains }).from(outreachSettings)
      .where(eq(outreachSettings.projectId, prospect.projectId));
    const refusal = pitchRefusal(prospect, settings?.blockedDomains ?? []);
    if (refusal) throw new ConflictException(refusal);
  }

  private async contextFor(tenant: string, project: Project, row: QuotedRow & Pick<PitchRow, 'consentRegion'>,
    prospectHost: string): Promise<PitchContext> {
    const profile = await this.profiles.find(tenant, project.id);
    const sender = await this.senderOf(project.id);
    const pageText = await this.quoteText(row);
    return { ownHosts: productTerms(project, profile).hosts, prospectHost, pageText,
      profileText: profileText(profile), sender, consentRegion: row.consentRegion ?? null };
  }

  // The thread a fresh pitch would compete with. A redirected thread gave way to a new address, so it does not count.
  private async activeThread(prospectId: string) {
    const [row] = await this.db.select().from(outreachThreads)
      .where(and(eq(outreachThreads.prospectId, prospectId), ne(outreachThreads.state, 'redirected')))
      .orderBy(desc(outreachThreads.createdAt)).limit(1);
    return row;
  }

  // An answer is written only for a thread whose latest reply asks for nothing the person must decide.
  private async refuseUnanswerable(db: Database, row: Pick<PitchRow, 'purpose' | 'threadId'>) {
    const answer = row.purpose === 'answer';
    if (!answer || !row.threadId) return;
    const [thread] = await db.select({ state: outreachThreads.state }).from(outreachThreads)
      .where(eq(outreachThreads.id, row.threadId));
    if (thread?.state === 'needs-you') throw new ConflictException(needsYouMessage);
    const [reply] = await db.select({ id: outreachReplies.id }).from(outreachReplies)
      .where(eq(outreachReplies.threadId, row.threadId)).limit(1);
    if (!reply) throw new ConflictException(noReplyYet);
  }

  // The page proposed in the pitch: one of the project's own sites, by default the product website.
  private targetFor(requested: string | undefined, project: Project, profile: Profile) {
    const hosts = productTerms(project, profile).hosts;
    const own = (address: string) => {
      const url = URL.parse(address);
      if (!url) return false;
      return hosts.some(host => matchesHost(url.hostname.toLowerCase().replace(/^www\./, ''), host));
    };
    if (requested) {
      if (!own(requested)) {
        throw new BadRequestException('Propose a page of your own site, such as one on ' + hosts.join(' or ') + '.');
      }
      return requested;
    }
    const website = profile?.websiteUrl;
    if (website && own(website)) return website;
    return 'https://' + project.domain + '/';
  }

  private recipientFor(input: PreparePitchDto, prospect: ProspectRow) {
    const name = input.recipientName ?? null;
    if (input.recipient) return { address: input.recipient.toLowerCase(), name };
    const contact = defaultRecipient(prospect.contacts ?? [], prospect.address);
    if (!contact) return { address: null, name };
    return { address: contact.value, name: name ?? contact.label };
  }

  async contacts(tenant: string, projectId: string, prospectId: string) {
    await this.research.project(tenant, projectId);
    return contactsView(await this.prospect(projectId, prospectId));
  }

  // Reads the prospect page and, when it links one, its site's contact page: two reads at most, on that site only.
  async refreshContacts(tenant: string, projectId: string, prospectId: string) {
    await this.research.project(tenant, projectId);
    const row = await this.prospect(projectId, prospectId);
    const site = new URL(row.address).origin;
    const read = await this.reader.document(row.address, site);
    let contacts: ContactPoint[] = [];
    if (read.state === 'found') {
      contacts = contactPoints(read.body, read.url);
      const contactPage = contacts.find(point => point.kind === 'contact-page');
      if (contactPage) {
        const page = await this.reader.document(contactPage.value, site);
        if (page.state === 'found') {
          const addresses = contactPoints(page.body, page.url).filter(point => point.kind === 'email');
          contacts = mergeContacts(contacts, addresses);
        }
      }
    }
    const [saved] = await this.db.update(mentionProspects)
      .set({ contacts, contactsState: read.state, contactsCheckedAt: new Date() })
      .where(eq(mentionProspects.id, row.id)).returning();
    return contactsView(saved!);
  }

  async sender(tenant: string, projectId: string) {
    await this.research.project(tenant, projectId);
    const [row] = await this.db.select().from(outreachSettings).where(eq(outreachSettings.projectId, projectId));
    return senderView(row);
  }

  // The footer of every open pitch follows the sender, so a changed sender needs those pitches approved again.
  async saveSender(tenant: string, projectId: string, input: OutreachSenderDto) {
    const project = await this.research.project(tenant, projectId);
    const sender: OutreachSender = { name: input.name, company: input.company ?? null,
      postalAddress: input.postalAddress ?? null, optOut: input.optOut ?? null };
    const footer = footerText(sender);
    const profile = await this.profiles.find(tenant, projectId);
    const ownHosts = productTerms(project, profile).hosts;
    const facts = profileText(profile);
    const pitchesUpdated = await this.db.transaction(async tx => {
      await tx.insert(outreachSettings).values({ projectId, sender })
        .onConflictDoUpdate({ target: outreachSettings.projectId, set: { sender, updatedAt: new Date() } });
      const open = await tx.select({ pitch: mentionPitches, host: mentionProspects.host }).from(mentionPitches)
        .innerJoin(mentionProspects, eq(mentionProspects.id, mentionPitches.prospectId))
        .where(and(eq(mentionPitches.projectId, projectId), inArray(mentionPitches.state, openPitchStates)))
        .for('update', { of: mentionPitches });
      let changed = 0;
      for (const { pitch, host } of open) {
        if (pitch.footer === footer) continue;
        const draft = { ...draftOf(pitch), footer };
        const pageText = await this.quoteText(pitch, tx);
        const context: PitchContext = { ownHosts, prospectHost: host, pageText, profileText: facts,
          sender, consentRegion: pitch.consentRegion ?? null };
        const checks = outreachChecks(draft, context, pitch.purpose);
        await tx.update(mentionPitches).set({ footer, checks, contentHash: pitchHash(draft),
          state: 'draft', approvedHash: null, approvedAt: null, revision: pitch.revision + 1, updatedAt: new Date() })
          .where(eq(mentionPitches.id, pitch.id));
        changed += 1;
      }
      return changed;
    });
    return { sender, defaultOptOut, pitchesUpdated };
  }

  private async readPage(prospect: ProspectRow) {
    const read = await this.reader.document(prospect.address, new URL(prospect.address).origin);
    let pageText: string | null = null;
    let tag: string | null = null;
    if (read.state === 'found') {
      pageText = visibleText(read.body).slice(0, pitchLimits.pageText);
      tag = pageLanguageTag(read.body);
    }
    return { pageText, tag };
  }

  // An open pitch whose page could not be read reads it again, so its quotes can be checked from then on. Its text
  // and its approval stay as they are.
  private async readAgain(tenant: string, project: Project, row: PitchRow, prospect: ProspectRow) {
    const { pageText, tag } = await this.readPage(prospect);
    if (pageText === null) return pitchView(row, prospect);
    const region = consentRegion(prospect.host, tag);
    const quoted = { pageText, consentRegion: region, purpose: row.purpose, threadId: row.threadId };
    const context = await this.contextFor(tenant, project, quoted, prospect.host);
    const [saved] = await this.db.update(mentionPitches).set({ pageText, consentRegion: region,
      checks: outreachChecks(draftOf(row), context, row.purpose), updatedAt: new Date() }).where(and(eq(mentionPitches.id, row.id),
      isNull(mentionPitches.pageText), inArray(mentionPitches.state, openPitchStates))).returning();
    if (saved) return pitchView(saved, prospect);
    const current = await this.pitch(project.id, row.id);
    return pitchView(current, prospect);
  }

  // A pitch goes only to a shortlisted prospect. Preparing reads the page once, for the quotes, and asking again
  // returns the open pitch, reading the page again when it could not be read before. Once a pitch was sent, the
  // prospect's thread holds what comes next.
  async prepare(tenant: string, projectId: string, input: PreparePitchDto) {
    const project = await this.research.project(tenant, projectId);
    const prospect = await this.prospect(projectId, input.prospectId);
    if (prospect.state !== 'shortlisted') throw new ConflictException(shortlistFirst);
    const thread = await this.activeThread(prospect.id);
    if (thread) throw new ConflictException(threadNextStep(thread.state));
    const open = await this.openPitch(prospect.id);
    if (open?.pageText === null) return this.readAgain(tenant, project, open, prospect);
    if (open) return pitchView(open, prospect);
    const profile = await this.profiles.find(tenant, projectId);
    const targetUrl = this.targetFor(input.targetUrl, project, profile);
    const { pageText, tag } = await this.readPage(prospect);
    const recipient = this.recipientFor(input, prospect);
    const sender = await this.senderOf(projectId);
    const region = consentRegion(prospect.host, tag);
    const draft: PitchDraft = { to: recipient.address, subject: '', body: '', footer: footerText(sender), targetUrl };
    const context: PitchContext = { ownHosts: productTerms(project, profile).hosts, prospectHost: prospect.host, pageText,
      profileText: profileText(profile), sender, consentRegion: region };
    const kind = input.kind ?? defaultPitchKind(prospect.reasons, prospect.reading ?? null);
    // The site's prospects are locked as shortlisting locks them, so the page cannot leave the shortlist and no other
    // page of the site can get a pitch while this one is added.
    const created = await this.db.transaction(async tx => {
      const site = await tx.select({ id: mentionProspects.id, state: mentionProspects.state }).from(mentionProspects)
        .where(and(eq(mentionProspects.projectId, projectId), eq(mentionProspects.host, prospect.host))).for('update');
      const current = site.find(item => item.id === prospect.id);
      if (current?.state !== 'shortlisted') throw new ConflictException(shortlistFirst);
      const [other] = await tx.select({ id: mentionPitches.id, address: mentionProspects.address }).from(mentionPitches)
        .innerJoin(mentionProspects, eq(mentionProspects.id, mentionPitches.prospectId))
        .where(and(eq(mentionPitches.projectId, projectId), eq(mentionProspects.host, prospect.host),
          ne(mentionPitches.prospectId, prospect.id), inArray(mentionPitches.state, openPitchStates))).limit(1);
      if (other) {
        throw new ConflictException(prospect.host + ' already has an open pitch, for ' + other.address + ' (pitch '
          + other.id + '). Send or skip that one first, so the site gets one pitch at a time.');
      }
      const [row] = await tx.insert(mentionPitches).values({ projectId, prospectId: prospect.id, kind,
        recipient: draft.to, recipientName: recipient.name, targetUrl, footer: draft.footer, pageText,
        consentRegion: region, checks: outreachChecks(draft, context, 'pitch'), contentHash: pitchHash(draft),
        origin: 'person' })
        .onConflictDoNothing().returning();
      return row;
    });
    if (created) return pitchView(created, prospect);
    const existing = await this.openPitch(prospect.id);
    if (!existing) throw new ConflictException('The pitch could not be prepared. Try again.');
    return pitchView(existing, prospect);
  }

  // The row of a new message in a thread: no text yet, the saved sender's footer, and the checks it starts with.
  async threadDraftValues(tenant: string, project: Project, prospect: ProspectRow, input: ThreadDraft):
    Promise<NewPitchRow> {
    const profile = await this.profiles.find(tenant, project.id);
    const sender = await this.senderOf(project.id);
    const draft: PitchDraft = { to: input.recipient, subject: input.subject, body: '', footer: footerText(sender),
      targetUrl: input.targetUrl };
    const pageText = await this.quoteText(input);
    const context: PitchContext = { ownHosts: productTerms(project, profile).hosts, prospectHost: prospect.host, pageText,
      profileText: profileText(profile), sender, consentRegion: input.consentRegion };
    return { projectId: project.id, prospectId: prospect.id, kind: input.kind, recipient: draft.to,
      recipientName: input.recipientName, targetUrl: draft.targetUrl, subject: draft.subject, footer: draft.footer,
      pageText: input.pageText, consentRegion: input.consentRegion, checks: outreachChecks(draft, context, input.purpose),
      contentHash: pitchHash(draft), origin: 'person', threadId: input.threadId, purpose: input.purpose };
  }

  async list(tenant: string, projectId: string, filters: { state: PitchState | null; prospectId: string | null },
    page: Page) {
    await this.research.project(tenant, projectId);
    const scope: SQL[] = [eq(mentionPitches.projectId, projectId)];
    if (filters.prospectId) scope.push(eq(mentionPitches.prospectId, filters.prospectId));
    const shown = [...scope];
    if (filters.state) shown.push(eq(mentionPitches.state, filters.state));
    const rows = await this.db.select({ pitch: mentionPitches, address: mentionProspects.address,
      host: mentionProspects.host, title: mentionProspects.title }).from(mentionPitches)
      .innerJoin(mentionProspects, eq(mentionProspects.id, mentionPitches.prospectId)).where(and(...shown))
      .orderBy(desc(mentionPitches.updatedAt), asc(mentionPitches.id)).limit(page.limit).offset(page.offset);
    const tallies = await this.db.select({ state: mentionPitches.state, total: count() }).from(mentionPitches)
      .where(and(...scope)).groupBy(mentionPitches.state);
    const counts = Object.fromEntries(pitchStates.map(state => [state, 0])) as Record<PitchState, number>;
    for (const tally of tallies) counts[tally.state] = tally.total;
    let total = Object.values(counts).reduce((sum, value) => sum + value, 0);
    if (filters.state) total = counts[filters.state];
    return { pitches: rows.map(row => pitchView(row.pitch, row)), total, counts, limit: page.limit,
      offset: page.offset };
  }

  // One pitch with the page text it was prepared from, so an agent can quote the page word for word.
  async get(tenant: string, projectId: string, id: string) {
    await this.research.project(tenant, projectId);
    const row = await this.pitch(projectId, id);
    const prospect = await this.prospect(projectId, row.prospectId);
    return { ...pitchView(row, prospect), pageText: row.pageText };
  }

  // Saves a new version. A change to what is sent drops the approval; the kind or the greeting name only does not.
  private async save(tenant: string, project: Project, row: PitchRow, prospect: ProspectRow, next: PitchFields,
    origin: PitchOrigin) {
    const draft = draftOf(next);
    const contentHash = pitchHash(draft);
    const sameText = contentHash === row.contentHash;
    const sameLabels = next.kind === row.kind && next.recipientName === row.recipientName;
    if (sameText && sameLabels) return pitchView(row, prospect);
    const context = await this.contextFor(tenant, project, row, prospect.host);
    const values: Partial<PitchRow> = { ...next, checks: outreachChecks(draft, context, row.purpose), contentHash,
      revision: row.revision + 1, updatedAt: new Date() };
    if (!sameText) Object.assign(values, { state: 'draft', approvedHash: null, approvedAt: null, origin });
    const byWriter = origin !== 'person';
    const takesOver = !sameText && origin !== row.origin;
    const notify = byWriter && takesOver;
    const saved = await this.db.transaction(async tx => {
      const [updated] = await tx.update(mentionPitches).set(values).where(and(eq(mentionPitches.id, row.id),
        eq(mentionPitches.revision, row.revision), inArray(mentionPitches.state, openPitchStates))).returning();
      if (!updated || !notify) return updated;
      await recordDraft(tx, { projectId: row.projectId, pitchId: row.id, revision: updated.revision, purpose: row.purpose,
        writer: origin, url: prospect.address, observedAt: updated.updatedAt });
      return updated;
    });
    if (!saved) throw new ConflictException(stale);
    return pitchView(saved, prospect);
  }

  private async editable(projectId: string, id: string, revision: number) {
    const row = await this.pitch(projectId, id);
    if (!isOpen(row)) throw new ConflictException(closedMessage(row));
    if (revision !== row.revision) {
      throw new ConflictException('The pitch changed since revision ' + revision + '. Read it again.');
    }
    return row;
  }

  async update(tenant: string, projectId: string, id: string, input: UpdatePitchDto) {
    const project = await this.research.project(tenant, projectId);
    const row = await this.editable(projectId, id, input.revision);
    const prospect = await this.prospect(projectId, row.prospectId);
    let targetUrl = row.targetUrl;
    if (input.targetUrl !== undefined) {
      const profile = await this.profiles.find(tenant, projectId);
      targetUrl = this.targetFor(input.targetUrl, project, profile);
    }
    let recipient = row.recipient;
    if (input.recipient !== undefined) recipient = lowerOrNull(input.recipient);
    const next: PitchFields = { ...fieldsOf(row), kind: kept(input.kind, row.kind), recipient,
      recipientName: kept(input.recipientName, row.recipientName), targetUrl, subject: kept(input.subject, row.subject),
      body: kept(input.body, row.body) };
    return this.save(tenant, project, row, prospect, next, 'person');
  }

  // The text an agent wrote, kept apart from the person's own edits.
  async draft(tenant: string, projectId: string, id: string, input: PitchDraftDto) {
    const project = await this.research.project(tenant, projectId);
    const row = await this.editable(projectId, id, input.revision);
    const prospect = await this.prospect(projectId, row.prospectId);
    const next: PitchFields = { ...fieldsOf(row), subject: input.subject, body: input.body };
    return this.save(tenant, project, row, prospect, next, 'agent');
  }

  // Approves exactly the version that was read. The checks run again against today's profile and sender first.
  async approve(tenant: string, projectId: string, id: string, input: ApprovePitchDto) {
    const project = await this.research.project(tenant, projectId);
    const row = await this.pitch(projectId, id);
    const prospect = await this.prospect(projectId, row.prospectId);
    if (!isOpen(row)) throw new ConflictException(closedMessage(row));
    await this.refuseUnpitchable(prospect);
    const alreadyApproved = row.state === 'approved' && row.approvedHash === input.contentHash;
    if (alreadyApproved) return pitchView(row, prospect);
    if (input.contentHash !== row.contentHash) {
      throw new ConflictException('The pitch changed since you read it. Read it again and approve what you read.');
    }
    const context = await this.contextFor(tenant, project, row, prospect.host);
    const checks = outreachChecks(draftOf(row), context, row.purpose);
    const blocking = blockingPitchChecks(checks);
    const approved = blocking.length === 0;
    const now = new Date();
    const values: Partial<PitchRow> = { checks, updatedAt: now };
    if (approved) Object.assign(values, { state: 'approved', approvedHash: row.contentHash, approvedAt: now });
    let cancelled: Partial<ReturnType<typeof cancelQueuedWrite>> = {};
    if (approved) cancelled = cancelQueuedWrite(approvedBeforeWriting);
    const [saved] = await this.db.update(mentionPitches).set({ ...values, ...cancelled })
      .where(and(eq(mentionPitches.id, row.id), eq(mentionPitches.contentHash, row.contentHash),
        inArray(mentionPitches.state, openPitchStates))).returning();
    if (!saved) throw new ConflictException(stale);
    if (!approved) throw new ConflictException('Fix these first: ' + blocking.map(check => check.message).join(' '));
    return pitchView(saved, prospect);
  }

  // Each pitch is approved on its own, by the hash of the version read: one that fails is skipped with the reason.
  async approveMany(tenant: string, projectId: string, input: ApprovePitchesDto) {
    await this.research.project(tenant, projectId);
    const approved: ReturnType<typeof pitchView>[] = [];
    const skipped: { index: number; pitchId: string | null; reason: string }[] = [];
    for (const [index, item] of input.pitches.entries()) {
      const entry = batchApproval(item);
      if ('reason' in entry) {
        skipped.push({ index, ...entry });
        continue;
      }
      try {
        approved.push(await this.approve(tenant, projectId, entry.pitchId, { contentHash: entry.contentHash }));
      } catch (error) {
        if (!(error instanceof HttpException)) throw error;
        skipped.push({ index, pitchId: entry.pitchId, reason: error.message });
      }
    }
    return { approved, skipped, summary: { approved: approved.length, skipped: skipped.length } };
  }

  // The approved text to send from the person's own mail app, or to copy.
  async handoff(tenant: string, projectId: string, id: string) {
    await this.research.project(tenant, projectId);
    const row = await this.pitch(projectId, id);
    const handed = row.state === 'approved' || row.state === 'sent';
    if (!handed) throw new ConflictException('Approve the pitch first. The hand-off gives only approved text.');
    if (row.approvedHash !== row.contentHash) throw new ConflictException(reapprove);
    // A sent pitch keeps showing the text that went out.
    if (row.state === 'approved') {
      const prospect = await this.prospect(projectId, row.prospectId);
      await this.refuseUnpitchable(prospect);
    }
    return { pitchId: row.id, state: row.state, contentHash: row.contentHash, ...pitchHandoff(draftOf(row)) };
  }

  async sent(tenant: string, projectId: string, id: string, input: PitchSentDto) {
    await this.research.project(tenant, projectId);
    const row = await this.pitch(projectId, id);
    const prospect = await this.prospect(projectId, row.prospectId);
    const namedVersion = row.approvedHash === input.contentHash;
    if (row.state === 'sent') {
      if (namedVersion) return pitchView(row, prospect);
      throw new ConflictException('This pitch was already recorded as sent, with another version of the text.');
    }
    if (row.state !== 'approved') throw new ConflictException('Approve the pitch before you record it as sent.');
    if (row.approvedHash !== row.contentHash) throw new ConflictException(reapprove);
    // The record names the version that went out, so a text approved after the hand-off was read is never recorded.
    if (!namedVersion) {
      throw new ConflictException('The approved text is not the version you name. Read the hand-off again and record '
        + 'only the text you sent.');
    }
    await this.refuseUnpitchable(prospect);
    const now = new Date();
    const saved = await this.db.transaction(async tx => {
      const [updated] = await tx.update(mentionPitches).set({ state: 'sent', sentAt: now, sentVia: input.via,
        sentNote: input.note ?? null, updatedAt: now }).where(and(eq(mentionPitches.id, row.id),
        eq(mentionPitches.state, 'approved'), eq(mentionPitches.contentHash, input.contentHash),
        eq(mentionPitches.approvedHash, input.contentHash))).returning();
      if (!updated) return undefined;
      return this.recordInThread(tx, updated, now);
    });
    if (!saved) throw new ConflictException(stale);
    return pitchView(saved, prospect);
  }

  // A sent first pitch opens its thread. A sent follow-up or answer means we wrote last again.
  private async recordInThread(tx: Transaction, pitch: PitchRow, now: Date) {
    if (pitch.purpose === 'pitch') return this.openThread(tx, pitch, now);
    if (!pitch.threadId) return pitch;
    const followUp = pitch.purpose === 'follow-up';
    let followUpsSent: SQL | undefined;
    if (followUp) followUpsSent = sql`${outreachThreads.followUpsSent} + 1`;
    await tx.update(outreachThreads).set({ state: 'sent', followUpsSent, lastOutgoingAt: now,
      revision: sql`${outreachThreads.revision} + 1`, updatedAt: now }).where(eq(outreachThreads.id, pitch.threadId));
    return pitch;
  }

  private async openThread(tx: Transaction, pitch: PitchRow, now: Date) {
    await tx.insert(outreachThreads).values({ projectId: pitch.projectId, prospectId: pitch.prospectId,
      openingPitchId: pitch.id, recipient: pitch.recipient, recipientName: pitch.recipientName, state: 'sent',
      lastOutgoingAt: now, createdAt: now, updatedAt: now }).onConflictDoNothing();
    const [thread] = await tx.select({ id: outreachThreads.id }).from(outreachThreads)
      .where(eq(outreachThreads.openingPitchId, pitch.id));
    const [linked] = await tx.update(mentionPitches).set({ threadId: thread!.id })
      .where(eq(mentionPitches.id, pitch.id)).returning();
    return linked!;
  }

  async skip(tenant: string, projectId: string, id: string, input: SkipPitchDto) {
    await this.research.project(tenant, projectId);
    const row = await this.pitch(projectId, id);
    const prospect = await this.prospect(projectId, row.prospectId);
    if (row.state === 'skipped') return pitchView(row, prospect);
    if (!isOpen(row)) throw new ConflictException(closedMessage(row));
    const [saved] = await this.db.update(mentionPitches).set({ state: 'skipped', skipReason: input.reason,
      updatedAt: new Date(), ...cancelQueuedWrite(skippedBeforeWriting) })
      .where(and(eq(mentionPitches.id, row.id), inArray(mentionPitches.state, openPitchStates))).returning();
    if (!saved) throw new ConflictException(stale);
    return pitchView(saved, prospect);
  }

  // Queues the pitch for the workspace's own model. Asking again while it is being written changes nothing.
  async write(tenant: string, projectId: string, id: string, input: WritePitchDto) {
    await this.research.project(tenant, projectId);
    const profile = await this.profiles.find(tenant, projectId);
    if (!profile) {
      throw new ConflictException('Save a product profile first, so Pinler knows what the pitch can say about it.');
    }
    await this.connections.writerContext(tenant, input.writerId);
    const current = await this.pitch(projectId, id);
    if (!isOpen(current)) throw new ConflictException(closedMessage(current));
    const prospect = await this.prospect(projectId, current.prospectId);
    await this.refuseUnpitchable(prospect);
    const queued = await this.db.transaction(async tx => {
      const [row] = await tx.select().from(mentionPitches)
        .where(and(eq(mentionPitches.projectId, projectId), eq(mentionPitches.id, id))).for('update');
      if (!row) throw new NotFoundException('This pitch is not in this project.');
      if (!isOpen(row)) throw new ConflictException(closedMessage(row));
      if (row.state === 'approved') {
        throw new ConflictException('This pitch is approved, so Pinler does not write over it. Edit it to make it a '
          + 'draft again, then ask.');
      }
      await this.refuseUnanswerable(tx, row);
      const busy = row.writeState === 'queued' || row.writeState === 'running';
      if (busy) return row;
      const [next] = await tx.update(mentionPitches).set({ writerId: input.writerId, writeState: 'queued',
        writeError: null, writeModel: null, writeInputTokens: null, writeOutputTokens: null,
        writeRequestedAt: new Date(), writeStartedAt: null, writeFinishedAt: null })
        .where(eq(mentionPitches.id, row.id)).returning();
      return next!;
    });
    return pitchView(queued, prospect);
  }

  // A crashed worker may already have spent tokens on the account. Never replay an ambiguous call.
  async failStale() {
    await this.db.update(mentionPitches).set({ writeState: 'failed', writeError: interrupted, writeFinishedAt: new Date() })
      .where(and(eq(mentionPitches.writeState, 'running'),
        lt(mentionPitches.writeStartedAt, sql`now() - interval '1 hour'`)));
  }

  async claim(): Promise<ClaimedPitch | undefined> {
    return this.db.transaction(async tx => {
      const [row] = await tx.select({ pitch: mentionPitches, tenant: projects.tenant }).from(mentionPitches)
        .innerJoin(projects, eq(projects.id, mentionPitches.projectId))
        .where(and(eq(mentionPitches.writeState, 'queued'), eq(mentionPitches.state, 'draft')))
        .orderBy(asc(mentionPitches.writeRequestedAt), asc(mentionPitches.id)).limit(1)
        .for('update', { of: mentionPitches, skipLocked: true });
      if (!row) return undefined;
      const [pitch] = await tx.update(mentionPitches).set({ writeState: 'running', writeStartedAt: new Date() })
        .where(eq(mentionPitches.id, row.pitch.id)).returning();
      return { pitch: pitch!, tenant: row.tenant };
    });
  }

  async writeClaimed({ pitch, tenant }: ClaimedPitch, signal: AbortSignal) {
    let reply: WriterReply | undefined;
    let stage: 'model' | 'save' = 'model';
    try {
      const project = await this.research.project(tenant, pitch.projectId);
      const prospect = await this.prospect(pitch.projectId, pitch.prospectId);
      await this.refuseUnpitchable(prospect);
      const profile = await this.profiles.find(tenant, pitch.projectId);
      if (!profile) throw new ConflictException('Save a product profile first, so Pinler knows what the pitch can say.');
      await this.refuseUnanswerable(this.db, pitch);
      const sender = await this.senderOf(pitch.projectId);
      const context = await this.connections.writerContext(tenant, pitch.writerId!);
      const deadline = AbortSignal.any([signal, AbortSignal.timeout(writingTimeout)]);
      const thread = await this.threadBrief(pitch);
      const brief: PitchBrief = { kind: pitch.kind, purpose: pitch.purpose, subject: pitch.subject,
        page: { address: prospect.address, title: prospect.title, text: pitch.pageText },
        reasons: prospect.reasons.map(reason => reason.detail), recipientName: pitch.recipientName,
        product: { name: profile.name, summary: profile.summary, description: profile.description,
          website: pitch.targetUrl }, targetUrl: pitch.targetUrl, senderName: sender?.name ?? null, ...thread };
      reply = await runWriter(pitch.writerId!, { messages: pitchPrompt(brief), maxTokens: writingMaxTokens,
        schema: pitchSchema, signal: deadline }, context);
      stage = 'save';
      const written = pitchFromReply(reply.text);
      const current = await this.pitch(pitch.projectId, pitch.id);
      if (current.revision !== pitch.revision) {
        throw new ConflictException('The pitch changed while Pinler wrote it. Ask again.');
      }
      await this.save(tenant, project, current, prospect, { ...fieldsOf(current),
        subject: writtenSubject(current, written.subject), body: written.body }, 'pinler');
      await this.finish(pitch.id, 'done', null, reply);
    } catch (error) {
      let message = failureMessage(error, stage);
      if (signal.aborted) message = restarted;
      await this.finish(pitch.id, 'failed', message, reply);
    }
  }

  // A follow-up is written from the first message; an answer also from the latest reply, which the prompt fences.
  private async threadBrief(pitch: PitchRow): Promise<Pick<PitchBrief, 'firstMessage' | 'reply'>> {
    const inThread = pitch.purpose !== 'pitch' && pitch.threadId !== null;
    if (!inThread) return { firstMessage: null, reply: null };
    const [first] = await this.db.select({ subject: mentionPitches.subject, body: mentionPitches.body })
      .from(outreachThreads).innerJoin(mentionPitches, eq(mentionPitches.id, outreachThreads.openingPitchId))
      .where(eq(outreachThreads.id, pitch.threadId!));
    let reply: string | null = null;
    if (pitch.purpose === 'answer') {
      const [latest] = await this.db.select({ text: outreachReplies.text }).from(outreachReplies)
        .where(eq(outreachReplies.threadId, pitch.threadId!))
        .orderBy(desc(outreachReplies.receivedAt), desc(outreachReplies.createdAt)).limit(1);
      reply = latest?.text ?? null;
    }
    return { firstMessage: first ?? null, reply };
  }

  private async finish(id: string, state: 'done' | 'failed', error: string | null, reply: WriterReply | undefined) {
    await this.db.update(mentionPitches).set({ writeState: state, writeError: error, writeFinishedAt: new Date(),
      writeModel: reply?.model ?? null, writeInputTokens: reply?.inputTokens ?? null,
      writeOutputTokens: reply?.outputTokens ?? null }).where(eq(mentionPitches.id, id));
  }
}

@Injectable()
export class PitchWriter implements OnApplicationBootstrap, BeforeApplicationShutdown {
  private readonly worker: QueueWorker<ClaimedPitch>;

  constructor(@Inject(PitchesService) pitches: PitchesService) {
    this.worker = new QueueWorker({
      name: PitchWriter.name,
      parallel: parallelJobs,
      prepare: () => pitches.failStale(),
      claim: () => pitches.claim(),
      run: (claimed, signal) => pitches.writeClaimed(claimed, signal),
      lost: 'A pitch writing job could not be recorded.',
      unavailable: 'The pitch writing queue could not be serviced. It will be checked again.',
    });
  }

  onApplicationBootstrap() {
    this.worker.start();
  }

  beforeApplicationShutdown() {
    return this.worker.shutdown();
  }

  wake() {
    return this.worker.wake();
  }
}
