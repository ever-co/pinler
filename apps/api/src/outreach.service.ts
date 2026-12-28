import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, asc, count, desc, eq, inArray, isNotNull, isNull, lt, lte, ne, or, sql, type SQL } from 'drizzle-orm';
import { ResearchDatabase } from './database.js';
import type { FollowUpSettingsDto, OutreachReplyDto, RedirectOutreachThreadDto, UpdateOutreachThreadDto } from './dto.js';
import {
  followUpCutoff, followUpDefaults, followUpDue, followUpDueAt, placementResult, readsAsNoAnswer, replyIsLatest,
  replyRequests, replySubject, stateAfterReply, threadNextStep, threadStates, type FollowUpSettings, type PitchPurpose, type ThreadState,
} from './outreach.js';
import { ListingReader } from './listing-reader.js';
import { recordFoundMention, recordLostMention, recordNeedsYou } from './outreach-notices.js';
import { openPitchStates } from './pitches.js';
import { needsYouMessage, pitchView, PitchesService, type ThreadDraft } from './pitches.service.js';
import { ProductProfilesService } from './product-profiles.service.js';
import { ResearchService, type Page } from './research.service.js';
import { mentionPitches, mentionProspects, outreachReplies, outreachSettings, outreachThreads } from './schema.js';

export type ThreadRow = typeof outreachThreads.$inferSelect;
type ReplyRow = typeof outreachReplies.$inferSelect;
type PitchRow = typeof mentionPitches.$inferSelect;
type ProspectRow = typeof mentionProspects.$inferSelect;
type ProspectLabel = Pick<ProspectRow, 'address' | 'host' | 'title'>;
type Opening = Pick<PitchRow, 'subject' | 'targetUrl'>;

// Replies pasted a few minutes ahead of the server clock are accepted; later ones are typing mistakes.
const clockSkewMs = 5 * 60_000;
const stale = 'The thread changed meanwhile. Read it again.';
const openMessage = 'Finish the open message to this prospect first: send it, or skip it.';

function iso(value: Date | null) {
  if (!value) return null;
  return value.toISOString();
}

export function threadView(row: ThreadRow, prospect: ProspectLabel, opening: Opening, settings: FollowUpSettings,
  now: Date) {
  return { id: row.id, prospectId: row.prospectId,
    prospect: { address: prospect.address, host: prospect.host, title: prospect.title },
    openingPitchId: row.openingPitchId, recipient: row.recipient, recipientName: row.recipientName,
    subject: opening.subject, targetUrl: opening.targetUrl, state: row.state, reasons: row.reasons,
    followUpsSent: row.followUpsSent, followUpDue: followUpDue(row, settings, now),
    followUpDueAt: iso(followUpDueAt(row, settings)), readsAsNoAnswer: readsAsNoAnswer(row, settings, now),
    lastOutgoingAt: iso(row.lastOutgoingAt), lastIncomingAt: iso(row.lastIncomingAt), note: row.note,
    placementUrl: row.placementUrl, placementCheckedAt: iso(row.placementCheckedAt),
    placementProblem: row.placementProblem, revision: row.revision, createdAt: row.createdAt.toISOString(), updatedAt: row.updatedAt.toISOString() };
}

type ReportEntry = { thread: ThreadRow; address: string; host: string; title: string | null; sentAt: Date | null };

export function reportLine(entry: ReportEntry) {
  const row = entry.thread;
  return { threadId: row.id, prospectId: row.prospectId, page: entry.address, host: entry.host, title: entry.title,
    recipient: row.recipient, state: row.state, sentAt: iso(entry.sentAt), followUpsSent: row.followUpsSent,
    lastReplyAt: iso(row.lastIncomingAt), placementUrl: row.placementUrl, placementCheckedAt: iso(row.placementCheckedAt),
    placementProblem: row.placementProblem, updatedAt: row.updatedAt.toISOString() };
}

function replyView(row: ReplyRow) {
  return { id: row.id, threadId: row.threadId, text: row.text, receivedAt: row.receivedAt.toISOString(),
    origin: row.origin, requests: row.requests, createdAt: row.createdAt.toISOString() };
}

function day(value: Date) {
  return value.toISOString().slice(0, 10);
}

function later(known: Date | null, next: Date) {
  if (!known) return next;
  if (known.getTime() > next.getTime()) return known;
  return next;
}

// Why no follow-up can be prepared now, with what to do instead, or null when one is due.
function followUpRefusal(thread: ThreadRow, settings: FollowUpSettings, now: Date) {
  if (thread.state === 'needs-you') return needsYouMessage;
  if (thread.state === 'replied') return 'They answered. Draft an answer instead of a follow-up.';
  if (thread.state !== 'sent') {
    return 'This thread is ' + thread.state + ', so no follow-up is due. Set it back to sent if you still wait for an '
      + 'answer.';
  }
  const followUpsOff = settings.limit === 0;
  if (followUpsOff) return 'Follow-ups are off for this project. Allow one under follow-up settings to send it.';
  const limitReached = thread.followUpsSent >= settings.limit;
  if (limitReached) {
    return 'This thread already got every follow-up your settings allow. Mark it no-answer if nothing comes.';
  }
  const dueAt = followUpDueAt(thread, settings);
  if (!dueAt) return 'This thread has no sent message to follow up yet.';
  const due = dueAt.getTime() <= now.getTime();
  if (!due) {
    return 'A follow-up is due on ' + day(dueAt) + '. Wait until then, or shorten the delay under follow-up settings.';
  }
  return null;
}

function answerRefusal(thread: ThreadRow) {
  if (thread.state === 'needs-you') return needsYouMessage;
  if (thread.state === 'sent') return 'They have not answered yet. Paste their reply in the thread first.';
  if (thread.state !== 'replied') {
    return 'This thread is ' + thread.state + '. Set it back to replied if you want to answer them.';
  }
  return null;
}

@Injectable()
export class OutreachService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(PitchesService) private readonly pitches: PitchesService,
    @Inject(ProductProfilesService) private readonly profiles: ProductProfilesService,
    @Inject(ListingReader) private readonly listings: ListingReader) {}

  private get db() {
    return this.storage.db;
  }

  private async settingsOf(projectId: string): Promise<FollowUpSettings> {
    const [row] = await this.db.select({ days: outreachSettings.followUpDays, limit: outreachSettings.followUpLimit })
      .from(outreachSettings).where(eq(outreachSettings.projectId, projectId));
    return row ?? { ...followUpDefaults };
  }

  private async thread(projectId: string, id: string) {
    const [row] = await this.db.select().from(outreachThreads)
      .where(and(eq(outreachThreads.projectId, projectId), eq(outreachThreads.id, id)));
    if (!row) throw new NotFoundException('This thread is not in this project.');
    return row;
  }

  private async prospect(row: ThreadRow) {
    const [prospect] = await this.db.select().from(mentionProspects).where(eq(mentionProspects.id, row.prospectId));
    return prospect!;
  }

  private async opening(row: ThreadRow) {
    const [pitch] = await this.db.select().from(mentionPitches).where(eq(mentionPitches.id, row.openingPitchId));
    return pitch!;
  }

  private async openPitch(prospectId: string) {
    const [row] = await this.db.select().from(mentionPitches)
      .where(and(eq(mentionPitches.prospectId, prospectId), inArray(mentionPitches.state, openPitchStates)));
    return row;
  }

  // Threads whose follow-up is due: we wrote last, under the limit, and the delay passed.
  private dueCondition(settings: FollowUpSettings, now: Date) {
    return and(eq(outreachThreads.state, 'sent'), lt(outreachThreads.followUpsSent, settings.limit),
      lte(outreachThreads.lastOutgoingAt, followUpCutoff(settings, now)));
  }

  async followUpSettings(tenant: string, projectId: string) {
    await this.research.project(tenant, projectId);
    return this.settingsOf(projectId);
  }

  // A new settings row starts the targeting at revision 0, as if it was never saved.
  async saveFollowUpSettings(tenant: string, projectId: string, input: FollowUpSettingsDto) {
    await this.research.project(tenant, projectId);
    const values = { followUpDays: input.days, followUpLimit: input.limit };
    await this.db.insert(outreachSettings).values({ projectId, ...values, revision: 0 })
      .onConflictDoUpdate({ target: outreachSettings.projectId, set: { ...values, updatedAt: new Date() } });
    return { days: input.days, limit: input.limit };
  }

  // Threads with follow-ups due first, then the latest changed. Counts give each state, whatever the state filter.
  async list(tenant: string, projectId: string, filters: { state: ThreadState | null; prospectId: string | null },
    page: Page) {
    await this.research.project(tenant, projectId);
    const settings = await this.settingsOf(projectId);
    const now = new Date();
    const scope: SQL[] = [eq(outreachThreads.projectId, projectId)];
    if (filters.prospectId) scope.push(eq(outreachThreads.prospectId, filters.prospectId));
    const shown = [...scope];
    if (filters.state) shown.push(eq(outreachThreads.state, filters.state));
    const due = this.dueCondition(settings, now);
    const dueFirst = sql`case when ${due} then 0 else 1 end`;
    const rows = await this.db.select({ thread: outreachThreads, address: mentionProspects.address,
      host: mentionProspects.host, title: mentionProspects.title, subject: mentionPitches.subject,
      targetUrl: mentionPitches.targetUrl }).from(outreachThreads)
      .innerJoin(mentionProspects, eq(mentionProspects.id, outreachThreads.prospectId))
      .innerJoin(mentionPitches, eq(mentionPitches.id, outreachThreads.openingPitchId)).where(and(...shown))
      .orderBy(dueFirst, desc(outreachThreads.updatedAt), asc(outreachThreads.id)).limit(page.limit).offset(page.offset);
    const tallies = await this.db.select({ state: outreachThreads.state, total: count() }).from(outreachThreads)
      .where(and(...scope)).groupBy(outreachThreads.state);
    const counts = Object.fromEntries(threadStates.map(state => [state, 0])) as Record<ThreadState, number>;
    for (const tally of tallies) counts[tally.state] = tally.total;
    let total = Object.values(counts).reduce((sum, value) => sum + value, 0);
    if (filters.state) total = counts[filters.state];
    const [dueTally] = await this.db.select({ total: count() }).from(outreachThreads).where(and(...scope, due));
    const threads = rows.map(row => threadView(row.thread, row, row, settings, now));
    return { threads, total, counts, followUpsDue: dueTally?.total ?? 0, followUpSettings: settings,
      limit: page.limit, offset: page.offset };
  }

  // Every thread of the project, oldest first, with when its pitch went out: the lines of the outreach report.
  async report(tenant: string, projectId: string, page: Page) {
    await this.research.project(tenant, projectId);
    const rows = await this.db.select({ thread: outreachThreads, address: mentionProspects.address,
      host: mentionProspects.host, title: mentionProspects.title, sentAt: mentionPitches.sentAt }).from(outreachThreads)
      .innerJoin(mentionProspects, eq(mentionProspects.id, outreachThreads.prospectId))
      .innerJoin(mentionPitches, eq(mentionPitches.id, outreachThreads.openingPitchId))
      .where(eq(outreachThreads.projectId, projectId))
      .orderBy(asc(outreachThreads.createdAt), asc(outreachThreads.id)).limit(page.limit).offset(page.offset);
    return rows.map(reportLine);
  }

  private async detail(row: ThreadRow) {
    const prospect = await this.prospect(row);
    const opening = await this.opening(row);
    const settings = await this.settingsOf(row.projectId);
    const replies = await this.db.select().from(outreachReplies).where(eq(outreachReplies.threadId, row.id))
      .orderBy(asc(outreachReplies.receivedAt), asc(outreachReplies.createdAt));
    const messages = await this.db.select().from(mentionPitches).where(eq(mentionPitches.threadId, row.id))
      .orderBy(asc(mentionPitches.createdAt), asc(mentionPitches.id));
    return { ...threadView(row, prospect, opening, settings, new Date()), replies: replies.map(replyView),
      messages: messages.map(message => pitchView(message, prospect)) };
  }

  // One thread with the replies pasted into it and every message it holds, sent or not, oldest first.
  async get(tenant: string, projectId: string, id: string) {
    await this.research.project(tenant, projectId);
    return this.detail(await this.thread(projectId, id));
  }

  async update(tenant: string, projectId: string, id: string, input: UpdateOutreachThreadDto) {
    await this.research.project(tenant, projectId);
    const row = await this.thread(projectId, id);
    if (input.revision !== row.revision) {
      throw new ConflictException('The thread changed since revision ' + input.revision + '. Read it again.');
    }
    let state = row.state;
    if (input.state !== undefined) state = input.state;
    let note = row.note;
    if (input.note !== undefined) note = input.note;
    let placementUrl = row.placementUrl;
    if (input.placementUrl !== undefined) placementUrl = input.placementUrl;
    const sameState = state === row.state;
    const sameText = note === row.note && placementUrl === row.placementUrl;
    if (sameState && sameText) return this.detail(row);
    const [saved] = await this.db.update(outreachThreads).set({ state, note, placementUrl, revision: row.revision + 1,
      updatedAt: new Date() }).where(and(eq(outreachThreads.id, row.id), eq(outreachThreads.revision, row.revision)))
      .returning();
    if (!saved) throw new ConflictException(stale);
    return this.detail(saved);
  }

  // Reads the placement page once. Every call is a GET on the page's own site.
  async checkPlacement(tenant: string, projectId: string, id: string) {
    await this.research.project(tenant, projectId);
    const row = await this.thread(projectId, id);
    if (row.state === 'redirected') throw new ConflictException(threadNextStep(row.state));
    if (!row.placementUrl) throw new ConflictException('Record the page that carries the mention first.');
    return this.detail(await this.readPlacement(row, row.placementUrl, false));
  }

  // The agreed or live thread whose page was read longest ago, before the cutoff. A page never read waits as long
  // after it was saved, since the person checks it then. Claiming it marks it read now, so two workers never read
  // the same page and one that fails waits for the next round.
  claimPlacement(checkedBefore: Date): Promise<ThreadRow | undefined> {
    return this.db.transaction(async tx => {
      const watched = inArray(outreachThreads.state, ['agreed', 'live']);
      const readBefore = lt(outreachThreads.placementCheckedAt, checkedBefore);
      const neverRead = and(isNull(outreachThreads.placementCheckedAt), lt(outreachThreads.updatedAt, checkedBefore));
      const [row] = await tx.select().from(outreachThreads)
        .where(and(watched, isNotNull(outreachThreads.placementUrl), or(readBefore, neverRead)))
        .orderBy(sql`${outreachThreads.placementCheckedAt} asc nulls first`, asc(outreachThreads.id)).limit(1)
        .for('update', { skipLocked: true });
      if (!row) return undefined;
      await tx.update(outreachThreads).set({ placementCheckedAt: new Date() }).where(eq(outreachThreads.id, row.id));
      return row;
    });
  }

  // Pinler's own daily read. Nobody is looking at the thread, so an agreed page that starts naming the product
  // raises the project's mention-live alerts, and a live page that stops naming it its mention-removed alerts.
  async recheckPlacement(row: ThreadRow) {
    await this.readPlacement(row, row.placementUrl!, true);
  }

  private async readPlacement(row: ThreadRow, url: string, notify: boolean) {
    const product = await this.profiles.listingTerms(row.projectId);
    const page = await this.listings.page(url, url, product.terms);
    const result = placementResult(row.state, page, product.name);
    const unchanged = result.state === row.state && result.problem === row.placementProblem;
    // The claim saved when the page was read. A new revision would refuse the edit a person has open and move the
    // thread to the top of the list every day.
    if (notify && unchanged) return row;
    const checkedAt = new Date();
    const wentAway = row.state === 'live' && result.state === 'removed';
    const wentLive = row.state !== 'live' && result.state === 'live';
    const saved = await this.db.transaction(async tx => {
      const [updated] = await tx.update(outreachThreads).set({ state: result.state, placementProblem: result.problem,
        placementCheckedAt: checkedAt, revision: row.revision + 1, updatedAt: checkedAt })
        .where(and(eq(outreachThreads.id, row.id), eq(outreachThreads.revision, row.revision))).returning();
      if (!updated || !notify) return updated;
      const mention = { projectId: row.projectId, threadId: row.id, url, observedAt: checkedAt };
      if (wentAway) await recordLostMention(tx, { ...mention, problem: result.problem });
      if (wentLive) await recordFoundMention(tx, mention);
      return updated;
    });
    if (!saved) throw new ConflictException(stale);
    return saved;
  }

  // A pasted reply is read with fixed rules. One that asks for money, a paid placement, a link back or a guest post
  // waits for the person; any other means they wrote last. When an agent recorded the one that waits, the person
  // was not there to read it, so it raises the project's needs-you alerts.
  async recordReply(tenant: string, projectId: string, id: string, input: OutreachReplyDto) {
    await this.research.project(tenant, projectId);
    const row = await this.thread(projectId, id);
    const now = new Date();
    let receivedAt = now;
    if (input.receivedAt) receivedAt = new Date(input.receivedAt);
    const ahead = receivedAt.getTime() > now.getTime() + clockSkewMs;
    if (ahead) throw new BadRequestException('Give when the reply arrived, which cannot be later than now.');
    const requests = replyRequests(input.text);
    const latest = replyIsLatest(row, receivedAt);
    const byAgent = input.origin === 'agent';
    const waits = latest && requests.length > 0;
    const notify = byAgent && waits;
    let url = '';
    if (notify) url = (await this.prospect(row)).address;
    const saved = await this.db.transaction(async tx => {
      const [reply] = await tx.insert(outreachReplies).values({ threadId: row.id, projectId, text: input.text, receivedAt,
        origin: input.origin ?? 'person', requests }).returning({ id: outreachReplies.id });
      if (notify) await recordNeedsYou(tx, { projectId, threadId: row.id, replyId: reply!.id, url, requests,
        observedAt: now });
      const changes: Partial<ThreadRow> = { lastIncomingAt: later(row.lastIncomingAt, receivedAt) };
      if (latest) Object.assign(changes, { state: stateAfterReply(requests), reasons: requests });
      const [updated] = await tx.update(outreachThreads).set({ ...changes, revision: sql`${outreachThreads.revision} + 1`,
        updatedAt: now }).where(eq(outreachThreads.id, row.id)).returning();
      return updated!;
    });
    return this.detail(saved);
  }

  // The reply text is gone with its row. The thread keeps its state, and reads its last reply from what is left.
  async deleteReply(tenant: string, projectId: string, id: string, replyId: string) {
    await this.research.project(tenant, projectId);
    const row = await this.thread(projectId, id);
    const saved = await this.db.transaction(async tx => {
      const [removed] = await tx.delete(outreachReplies).where(and(eq(outreachReplies.id, replyId),
        eq(outreachReplies.threadId, row.id))).returning({ id: outreachReplies.id });
      if (!removed) throw new NotFoundException('This reply is not in this thread.');
      const [last] = await tx.select().from(outreachReplies).where(eq(outreachReplies.threadId, row.id))
        .orderBy(desc(outreachReplies.receivedAt), desc(outreachReplies.createdAt)).limit(1);
      const [updated] = await tx.update(outreachThreads).set({ lastIncomingAt: last?.receivedAt ?? null,
        reasons: last?.requests ?? [], revision: sql`${outreachThreads.revision} + 1`, updatedAt: new Date() })
        .where(eq(outreachThreads.id, row.id)).returning();
      return updated!;
    });
    return this.detail(saved);
  }

  // A thread holds one open message at a time. Asking again for the same kind of message returns it.
  private async openDraft(tenant: string, row: ThreadRow, purpose: PitchPurpose) {
    const project = await this.research.project(tenant, row.projectId);
    const prospect = await this.prospect(row);
    const opening = await this.opening(row);
    const draft: ThreadDraft = { purpose, threadId: row.id, kind: opening.kind, recipient: row.recipient,
      recipientName: row.recipientName, targetUrl: opening.targetUrl, subject: replySubject(opening.subject),
      pageText: opening.pageText, consentRegion: opening.consentRegion ?? null };
    const values = await this.pitches.threadDraftValues(tenant, project, prospect, draft);
    const [created] = await this.db.insert(mentionPitches).values(values).onConflictDoNothing().returning();
    if (created) return pitchView(created, prospect);
    const open = await this.openPitch(prospect.id);
    const same = open?.threadId === row.id && open.purpose === purpose;
    if (!same) throw new ConflictException(openMessage);
    return pitchView(open, prospect);
  }

  // The open message of this thread when it is of this kind, or a refusal when another message is open.
  private async existingDraft(row: ThreadRow, purpose: PitchPurpose) {
    const open = await this.openPitch(row.prospectId);
    if (!open) return undefined;
    const same = open.threadId === row.id && open.purpose === purpose;
    if (!same) throw new ConflictException(openMessage);
    return pitchView(open, await this.prospect(row));
  }

  async followUp(tenant: string, projectId: string, id: string) {
    await this.research.project(tenant, projectId);
    const row = await this.thread(projectId, id);
    const existing = await this.existingDraft(row, 'follow-up');
    if (existing) return existing;
    const settings = await this.settingsOf(projectId);
    const refusal = followUpRefusal(row, settings, new Date());
    if (refusal) throw new ConflictException(refusal);
    return this.openDraft(tenant, row, 'follow-up');
  }

  // Pinler and agents answer only an ordinary reply. A reply asking for something only the person decides is theirs.
  async replyDraft(tenant: string, projectId: string, id: string) {
    await this.research.project(tenant, projectId);
    const row = await this.thread(projectId, id);
    const refusal = answerRefusal(row);
    if (refusal) throw new ConflictException(refusal);
    const existing = await this.existingDraft(row, 'answer');
    if (existing) return existing;
    return this.openDraft(tenant, row, 'answer');
  }

  // The reply gave another address: this thread ends as redirected, and a fresh pitch to that address starts the
  // next one when it is sent.
  async redirect(tenant: string, projectId: string, id: string, input: RedirectOutreachThreadDto) {
    const project = await this.research.project(tenant, projectId);
    const row = await this.thread(projectId, id);
    if (row.state === 'redirected') {
      throw new ConflictException('This thread was already redirected. Use the pitch it opened for the new address.');
    }
    const prospect = await this.prospect(row);
    if (prospect.state !== 'shortlisted') {
      throw new ConflictException('Shortlist this prospect first. Pitches go only to pages you chose.');
    }
    const open = await this.openPitch(prospect.id);
    if (open) throw new ConflictException(openMessage);
    const opening = await this.opening(row);
    const draft: ThreadDraft = { purpose: 'pitch', threadId: null, kind: opening.kind,
      recipient: input.recipient.toLowerCase(), recipientName: input.recipientName ?? null,
      targetUrl: opening.targetUrl, subject: '', pageText: opening.pageText,
      consentRegion: opening.consentRegion ?? null };
    const values = await this.pitches.threadDraftValues(tenant, project, prospect, draft);
    const created = await this.db.transaction(async tx => {
      const [pitch] = await tx.insert(mentionPitches).values(values).onConflictDoNothing().returning();
      if (!pitch) throw new ConflictException(openMessage);
      const [moved] = await tx.update(outreachThreads).set({ state: 'redirected',
        revision: sql`${outreachThreads.revision} + 1`, updatedAt: new Date() })
        .where(and(eq(outreachThreads.id, row.id), ne(outreachThreads.state, 'redirected'))).returning();
      if (!moved) throw new ConflictException(stale);
      return pitch;
    });
    return pitchView(created, prospect);
  }
}
