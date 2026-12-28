import { BadGatewayException, BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, count, desc, eq, gte, inArray, isNull, lt, min, notInArray, or, sql, type SQL } from 'drizzle-orm';
import { entryPath, entryValues, entryWithSummary, githubRepository, mcpListingUrl, mcpServerName, prepareSubmission, searchAddress,
  searchMatch, summaryMaxLength, type Playbook, type Prepared, type ProductKind, type TargetFile } from '@ever-pinler/destinations';
import { runWriter, type AccountContext, type WriterMessage, type WriterReply } from '@ever-pinler/providers';
import { UnreadableReply } from './article-prompt.js';
import { ConnectionsService } from './connections.service.js';
import { ResearchDatabase } from './database.js';
import { siteMetrics, targetSite } from './destination-metrics.js';
import { DestinationsService, summary as destinationSummary } from './destinations.service.js';
import { profileSummaryMaxLength, type ApproveSubmissionDto, type PrepareSubmissionDto, type SubmissionDraftDto,
  type SubmissionResultDto } from './dto.js';
import { GitHubAccount, GitHubStepError } from './github-account.js';
import { GitHubConnectionService } from './github-connection.js';
import { GitHubReader, type PullRequestMention } from './github-reader.js';
import { linkedLists } from './list-links.js';
import { recordRemoval } from './listing-checks.js';
import { ListingReader, productAddresses, unqueried, type ListingPage, type ProductLink } from './listing-reader.js';
import { findSent, sendBranch, sendOnGitHub, type SendReceipt } from './github-send.js';
import { ProductProfilesService, type ProductProfile } from './product-profiles.service.js';
import { RegistryReader } from './registry-reader.js';
import { threadOutcome, type ThreadKind, type ThreadOutcome } from './submission-tracking.js';
import { agentSteps, manualLink, receiptFor, sameReceipt } from './submission-handoff.js';
import { reportRow } from './submission-report.js';
import { summaryFromReply, summaryPrompt, summarySchema } from './summary-prompt.js';
import type { Page } from './research.service.js';
import { closedSubmissionStates, projects, submissionEvents, submissions, submissionStates, type SubmissionState } from './schema.js';

type SubmissionRow = typeof submissions.$inferSelect;
type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];
type Draft = { section: string | null; entry: string | null };
type SearchCheck = { url: string; state: 'seen' | 'not-seen' | 'unreadable' };
type Built = Prepared & { earlier: PullRequestMention[] | null; file: TargetFile | null; search: SearchCheck | null;
  linkedLists: string[] };
const editable: SubmissionState[] = ['draft', 'approved'];
const withdrawable: SubmissionState[] = ['draft', 'approved', 'needs_you', 'uncertain'];
const followed: SubmissionState[] = ['sent', 'needs_you'];
// A published server stays followed while the registry lists it, so a removal shows.
const followedListing: SubmissionState[] = ['sent', 'listed'];
const threadLabels: Record<ThreadKind, string> = { 'pull-request': 'pull request', issue: 'issue' };
const sendAttempts = 5;
const sendLeaseMs = 120_000;
const defaultSendsPerDay = 1;
const summaryMaxTokens = 1024;
const summaryTimeout = 60_000;

function sendsPerDay() {
  const value = Number(process.env.PINLER_SUBMISSION_SENDS_PER_DAY ?? defaultSendsPerDay);
  if (!Number.isInteger(value) || value < 1) return defaultSendsPerDay;
  return value;
}

function threadKind(kind: string | undefined): ThreadKind | null {
  if (kind === 'pull-request' || kind === 'issue') return kind;
  return null;
}
const reapprove = 'The entry changed since it was approved. Review it again.';

function searchState(page: ListingPage): SearchCheck['state'] {
  if (page.state !== 'found') return 'unreadable';
  if (page.mentions) return 'seen';
  return 'not-seen';
}

// What preparing read on the destination. The search outcome stays out of the content hash, so a failed read keeps an approval.
function readDetail(built: Built) {
  let detail: Record<string, unknown> = { contentHash: built.hash, problems: built.problems.length, earlierPullRequests: built.earlier };
  if (built.linkedLists.length) detail = { ...detail, linkedLists: built.linkedLists };
  if (!built.search) return detail;
  return { ...detail, search: built.search };
}

// The file Pinler read to place a list entry also names the lists it links to, which can be the next places to list the product.
function listsLinkedFrom(target: Playbook['target'], file: TargetFile | null) {
  if (target?.layout !== 'markdown-list') return [];
  if (!file) return [];
  return linkedLists(file.content, target.repository);
}

// Stored events come back with their keys in the database's order, so links are compared field by field. An entry
// listed before links were recorded has nothing to compare, so its first reading is recorded.
function sameLink(recorded: unknown, link: ProductLink | null) {
  if (recorded === undefined) return false;
  const earlier = recorded as ProductLink | null;
  if (earlier === null || link === null) return earlier === link;
  const sameRel = earlier.rel.join(' ') === link.rel.join(' ');
  return earlier.href === link.href && sameRel;
}

type ListingReading = Pick<ListingPage, 'link' | 'indexable'>;

// An entry checked before the index permission was recorded has nothing to compare either.
function sameReading(recorded: Record<string, unknown> | undefined, reading: ListingReading) {
  if (!recorded) return false;
  if (recorded.indexable !== reading.indexable) return false;
  return sameLink(recorded.link, reading.link ?? null);
}

function followedStates(receipt: SubmissionRow['receipt']) {
  if (receipt?.kind === 'listing') return followedListing;
  return followed;
}
const isUniqueViolation = (error: unknown) => (error as { code?: string; cause?: { code?: string } })?.code === '23505'
  || (error as { cause?: { code?: string } })?.cause?.code === '23505';

@Injectable()
export class SubmissionsService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ProductProfilesService) private readonly profiles: ProductProfilesService,
    @Inject(DestinationsService) private readonly destinations: DestinationsService,
    @Inject(GitHubReader) private readonly github: GitHubReader,
    @Inject(GitHubConnectionService) private readonly connection: GitHubConnectionService,
    @Inject(GitHubAccount) private readonly account: GitHubAccount,
    @Inject(RegistryReader) private readonly registry: RegistryReader,
    @Inject(ListingReader) private readonly listings: ListingReader,
    @Inject(ConnectionsService) private readonly connections: ConnectionsService) {}
  private get db() { return this.storage.db; }

  private view(row: SubmissionRow) {
    const { requestKey: _, ...submission } = row;
    let destination = null;
    try {
      destination = destinationSummary(this.destinations.playbook(row.destinationId));
    } catch {
      destination = null;
    }
    return { ...submission, destination };
  }

  // A server the registry already lists gets its next version from its own release, never a second entry.
  private async listedOnRegistry(profile: ProductProfile) {
    const name = mcpServerName(profile.repositoryUrl);
    if (!name) return false;
    const listing = await this.registry.listing(name);
    if (!listing) return false;
    return listing.status !== 'deleted';
  }

  // Looks for the product's website, repository or result link in the destination's own search, never for its name: a
  // results page repeats the query whether or not it found anything.
  private async searchCheck(playbook: Playbook, profile: ProductProfile): Promise<SearchCheck | null> {
    if (!playbook.search) return null;
    const url = searchAddress(playbook.search.url, profile);
    const shown = productAddresses(profile);
    const match = playbook.search.match;
    let result: string | null = null;
    if (match) result = searchMatch(match, profile);
    if (result) shown.push(result);
    const terms = unqueried(shown, url);
    if (!terms.length) return null;
    const page = await this.listings.page(url, playbook.url, terms);
    return { url, state: searchState(page) };
  }

  // Reads the destination as it is now. Every read is a GET: preparing never changes anything on GitHub.
  private async build(playbook: Playbook, profile: ProductProfile, draft: Draft, approved = false) {
    const target = playbook.target;
    let file = null;
    let pathExists = false;
    if (target?.layout === 'markdown-list') file = await this.github.file(target.repository, target.file);
    if (target?.layout === 'file-per-entry') {
      const path = entryPath(target.path, entryValues(profile, draft.section ?? ''));
      file = await this.github.head(target.repository);
      if (path !== null) pathExists = await this.github.exists(target.repository, path);
    }
    // Only the owner of the repository can publish under its name, so once the entry is approved a listing under that
    // name is the person's own publish, to be recorded, never a duplicate.
    const registryEntry = playbook.registry?.api === 'mcp-registry';
    if (registryEntry && !approved) pathExists = await this.listedOnRegistry(profile);
    const search = await this.searchCheck(playbook, profile);
    const listedInSearch = search?.state === 'seen';
    const prepared = prepareSubmission({ playbook, profile: { ...profile, kind: profile.kind as ProductKind },
      facts: { repository: profile.facts, openSource: profile.openSource }, section: draft.section, file, pathExists,
      entry: draft.entry, listedInSearch });
    let earlier: PullRequestMention[] | null = null;
    if (playbook.method === 'github-pull-request' && target) {
      const repository = githubRepository(profile.repositoryUrl);
      const term = repository ? repository.owner + '/' + repository.repo : profile.name;
      earlier = await this.github.mentions(target.repository, term);
    }
    return { ...prepared, earlier, file, search, linkedLists: listsLinkedFrom(target, file) };
  }

  private async replay(projectId: string, requestKey: string | null, destinationId: string) {
    if (!requestKey) return undefined;
    const [row] = await this.db.select().from(submissions).where(and(eq(submissions.projectId, projectId),
      eq(submissions.requestKey, requestKey)));
    if (row && row.destinationId !== destinationId) throw new ConflictException('This idempotency key belongs to another request.');
    return row;
  }

  async prepare(tenant: string, projectId: string, input: PrepareSubmissionDto, requestKey: string | null) {
    const profile = await this.profiles.read(tenant, projectId);
    const playbook = this.destinations.playbook(input.destinationId);
    const existing = await this.replay(projectId, requestKey, playbook.id);
    if (existing) return this.view(existing);
    const draft = { section: input.section ?? null, entry: null };
    const built = await this.build(playbook, profile, draft);
    let saved: SubmissionRow | undefined;
    try {
      saved = await this.db.transaction(async tx => {
        const [row] = await tx.insert(submissions).values({ projectId, destinationId: playbook.id,
          destinationRevision: playbook.revision, profileRevision: profile.revision, section: draft.section,
          change: built.change, contentHash: built.hash, problems: built.problems,
          sections: built.sections.map(section => section.heading), requestKey }).returning();
        await tx.insert(submissionEvents).values({ submissionId: row!.id, kind: 'prepared', state: 'draft',
          detail: readDetail(built) });
        return row;
      });
    } catch (error) {
      if (!isUniqueViolation(error)) throw error;
      const replayed = await this.replay(projectId, requestKey, playbook.id);
      if (replayed) return this.view(replayed);
      throw new ConflictException(playbook.name + ' already has an open submission for this product. Open it instead of preparing a new one.');
    }
    return this.view(saved!);
  }

  async list(tenant: string, projectId: string, page: Page, state?: string) {
    await this.profiles.find(tenant, projectId);
    if (state !== undefined && !(submissionStates as readonly string[]).includes(state)) throw new BadRequestException('Unknown submission state.');
    const rows = await this.db.select().from(submissions).where(and(eq(submissions.projectId, projectId),
      state ? eq(submissions.state, state as SubmissionState) : undefined))
      .orderBy(desc(submissions.updatedAt), desc(submissions.id)).limit(page.limit).offset(page.offset);
    return rows.map(row => this.view(row));
  }

  private async row(tenant: string, projectId: string, submissionId: string) {
    await this.profiles.find(tenant, projectId);
    const [row] = await this.db.select().from(submissions).where(and(eq(submissions.projectId, projectId),
      eq(submissions.id, submissionId)));
    if (!row) throw new NotFoundException('Submission was not found.');
    return row;
  }

  async read(tenant: string, projectId: string, submissionId: string) {
    const row = await this.row(tenant, projectId, submissionId);
    const events = await this.db.select().from(submissionEvents).where(eq(submissionEvents.submissionId, row.id))
      .orderBy(desc(submissionEvents.createdAt), desc(submissionEvents.id)).limit(50);
    return { ...this.view(row), events };
  }

  // A changed entry invalidates any earlier approval, because the approval names the exact content. So does a new problem
  // with the same content, such as the list now mentioning the product elsewhere.
  private async rebuild(tenant: string, projectId: string, row: SubmissionRow, draft: Draft, kind: string) {
    if (!editable.includes(row.state)) throw new ConflictException('Only a submission that has not been sent can be prepared again.');
    const profile = await this.profiles.read(tenant, projectId);
    const playbook = this.destinations.playbook(row.destinationId);
    const approved = row.state === 'approved';
    const built = await this.build(playbook, profile, draft, approved);
    return this.storeBuilt(row, { draft, built, playbook, profile }, kind, null);
  }

  // A changed entry goes back to draft and loses its approval, which named the content as it was.
  private async storeBuilt(row: SubmissionRow, input: { draft: Draft; built: Built; playbook: Playbook; profile: ProductProfile },
    kind: string, error: string | null) {
    const { draft, built, playbook, profile } = input;
    const changed = built.hash !== row.contentHash;
    const reopened = changed || built.problems.length > 0;
    const state: SubmissionState = reopened ? 'draft' : row.state;
    return this.db.transaction(async tx => {
      const [saved] = await tx.update(submissions).set({ section: draft.section, entryOverride: draft.entry,
        destinationRevision: playbook.revision, profileRevision: profile.revision, change: built.change,
        contentHash: built.hash, problems: built.problems, sections: built.sections.map(section => section.heading), state,
        approvedHash: reopened ? null : row.approvedHash, approvedAt: reopened ? null : row.approvedAt, error, updatedAt: new Date() })
        .where(and(eq(submissions.id, row.id), eq(submissions.state, row.state))).returning();
      if (!saved) throw new ConflictException('The submission changed while it was being prepared. Read it again.');
      await tx.insert(submissionEvents).values({ submissionId: row.id, kind, state,
        detail: { ...readDetail(built), changed } });
      return this.view(saved);
    });
  }

  async updateDraft(tenant: string, projectId: string, submissionId: string, input: SubmissionDraftDto) {
    const row = await this.row(tenant, projectId, submissionId);
    const section = input.section === undefined ? row.section : input.section;
    const entry = input.entry === undefined ? row.entryOverride : input.entry;
    return this.rebuild(tenant, projectId, row, { section, entry }, 'edited');
  }

  // Asks the workspace's own writing model for a summary that fits this destination. Nothing is saved: the person or their
  // agent reads it and keeps it through the draft, which clears an earlier approval like any other edit.
  async suggestSummary(tenant: string, projectId: string, submissionId: string, writerId: string) {
    const row = await this.row(tenant, projectId, submissionId);
    if (!editable.includes(row.state)) throw new ConflictException('Only a submission that has not been sent can get a new summary.');
    const playbook = this.destinations.playbook(row.destinationId);
    if (playbook.policy.generatedText === 'forbidden') {
      throw new ConflictException(playbook.name + ' refuses generated text. Write its summary in your own words.');
    }
    const profile = await this.profiles.read(tenant, projectId);
    const context = await this.connections.writerContext(tenant, writerId);
    const maxLength = summaryMaxLength(playbook) ?? profileSummaryMaxLength;
    const destination = { name: playbook.name, kind: playbook.kind.replace(/-/g, ' '), topics: playbook.topics,
      checklist: playbook.policy.checklist };
    const messages = summaryPrompt({ destination, product: profile, maxLength });
    const reply = await this.writeSummary(writerId, messages, context);
    const summary = this.readSummary(reply, maxLength);
    return { writerId, summary, entry: entryWithSummary(playbook, profile, summary, row.section), maxLength,
      model: reply.model ?? null, inputTokens: reply.inputTokens ?? null, outputTokens: reply.outputTokens ?? null };
  }

  // Writer plugins report plain sentences a person can act on.
  private async writeSummary(writerId: string, messages: WriterMessage[], context: AccountContext) {
    try {
      return await runWriter(writerId, { messages, maxTokens: summaryMaxTokens, schema: summarySchema,
        signal: AbortSignal.timeout(summaryTimeout) }, context);
    } catch (error) {
      let message = 'The writing model did not answer. Try again.';
      if (error instanceof Error && error.message) message = error.message;
      throw new BadGatewayException(message);
    }
  }

  private readSummary(reply: WriterReply, maxLength: number) {
    try {
      return summaryFromReply(reply.text, maxLength);
    } catch (error) {
      if (error instanceof UnreadableReply) throw new BadGatewayException(error.message);
      throw error;
    }
  }

  async refresh(tenant: string, projectId: string, submissionId: string) {
    const row = await this.row(tenant, projectId, submissionId);
    return this.rebuild(tenant, projectId, row, { section: row.section, entry: row.entryOverride }, 'refreshed');
  }

  // Moves a submission only from the state and content it was read in, so two concurrent changes cannot both apply.
  private async transition(row: SubmissionRow, values: Partial<SubmissionRow>, kind: string, detail: Record<string, unknown>,
    also?: (tx: Transaction) => Promise<void>) {
    const state = values.state ?? row.state;
    const unchanged = and(eq(submissions.id, row.id), eq(submissions.state, row.state), eq(submissions.contentHash, row.contentHash));
    return this.db.transaction(async tx => {
      const [saved] = await tx.update(submissions).set({ ...values, updatedAt: new Date() }).where(unchanged).returning();
      if (!saved) throw new ConflictException('The submission changed meanwhile. Read it again.');
      await tx.insert(submissionEvents).values({ submissionId: row.id, kind, state, detail });
      if (also) await also(tx);
      return this.view(saved);
    });
  }

  private async close(tenant: string, projectId: string, submissionId: string, allowed: SubmissionState[], state: SubmissionState) {
    const row = await this.row(tenant, projectId, submissionId);
    if (row.state === state) return this.view(row);
    if (!allowed.includes(row.state)) {
      throw new ConflictException('A ' + row.state.replace('_', ' ') + ' submission cannot be ' + state + '.');
    }
    return this.transition(row, { state }, state, { from: row.state });
  }

  // The approval names the exact content the person saw, so a later edit or a changed list needs a new approval.
  async approve(tenant: string, projectId: string, submissionId: string, input: ApproveSubmissionDto) {
    const row = await this.row(tenant, projectId, submissionId);
    const approvedAlready = row.state === 'approved' && row.approvedHash === input.contentHash;
    if (approvedAlready) return this.view(row);
    if (row.state !== 'draft') throw new ConflictException('Only a draft can be approved.');
    if (input.contentHash !== row.contentHash) {
      throw new ConflictException('The entry changed since it was shown. Review it again before approving it.');
    }
    if (row.problems.length) throw new ConflictException('Solve the problems listed on the entry before approving it.');
    const playbook = this.destinations.playbook(row.destinationId);
    const takesNothing = playbook.automation === 'closed' || playbook.method === 'none';
    if (takesNothing) throw new ConflictException(playbook.name + ' does not take submissions.');
    if (!agentSteps(row.change).length) throw new ConflictException('Pinler has no way to send an entry to ' + playbook.name + ' yet.');
    const approval = { state: 'approved' as const, approvedHash: row.contentHash, approvedAt: new Date(), error: null };
    return this.transition(row, approval, 'approved', { contentHash: row.contentHash });
  }

  // Everything the person's own agent needs to send the approved entry with the GitHub login on its machine.
  async handoff(tenant: string, projectId: string, submissionId: string) {
    const row = await this.row(tenant, projectId, submissionId);
    if (row.state === 'sent') return this.handedOver(row, [], null);
    if (row.state !== 'approved') throw new ConflictException('Approve the entry before sending it.');
    if (row.approvedHash !== row.contentHash) throw new ConflictException(reapprove);
    const steps = agentSteps(row.change);
    if (!steps.length) throw new ConflictException('This destination is not sent through a pull request, an issue, a form or a registry.');
    return this.handedOver(row, steps, manualLink(row.change));
  }

  // A sent entry tells where it went and gives nothing to send it a second time.
  private handedOver(row: SubmissionRow, steps: string[], link: string | null) {
    const { checklist, ...change } = row.change;
    return { submissionId: row.id, state: row.state, contentHash: row.contentHash, destination: this.view(row).destination,
      change, checklist, steps, manualLink: link, receipt: row.receipt ?? null };
  }

  // The destination's own site, where its listing pages live.
  private siteOf(destinationId: string) {
    try {
      return this.destinations.playbook(destinationId).url;
    } catch {
      return null;
    }
  }

  async recordResult(tenant: string, projectId: string, submissionId: string, input: SubmissionResultDto) {
    const row = await this.row(tenant, projectId, submissionId);
    const receipt = receiptFor(row.change, input.url, this.siteOf(row.destinationId));
    if (typeof receipt === 'string') throw new BadRequestException(receipt);
    if (row.state === 'sent') {
      const recorded = row.receipt;
      if (recorded && sameReceipt(recorded, receipt)) return this.view(row);
      // A form often answers with a confirmation first. The listing page it leads to can be recorded once it exists, and a
      // listing page recorded by mistake can be replaced until the destination shows the product.
      const listingFound = recorded?.kind === 'form' && receipt.kind === 'listing';
      const listingMoved = recorded?.kind === 'listing' && receipt.kind === 'listing';
      if (listingFound || listingMoved) return this.transition(row, { receipt }, 'recorded', { receipt });
      throw new ConflictException('This submission was already recorded at ' + row.receipt?.url + '.');
    }
    // After an interrupted send, the person can record the pull request they found on GitHub.
    const recordable = row.state === 'approved' || row.state === 'uncertain';
    if (!recordable) throw new ConflictException('Approve the entry before recording where it was sent.');
    if (row.approvedHash !== row.contentHash) throw new ConflictException(reapprove);
    const route = input.route ?? 'manual';
    return this.transition(row, { state: 'sent', route, receipt }, 'sent', { route, receipt });
  }

  // Records a check that changed nothing, without moving the entry up the list.
  private async noted(row: SubmissionRow, values: Partial<SubmissionRow>) {
    const [saved] = await this.db.update(submissions).set(values)
      .where(and(eq(submissions.id, row.id), eq(submissions.state, row.state))).returning();
    return this.view(saved ?? row);
  }

  // Reads where the sent pull request or issue stands. Every call is a GET.
  async checkRow(row: SubmissionRow) {
    if (row.receipt?.kind === 'listing') return this.checkListing(row);
    const kind = threadKind(row.receipt?.kind);
    const number = row.receipt?.number;
    if (!kind || !number) {
      throw new ConflictException('Pinler follows pull requests, issues and listing pages. Record the listing page once the destination shows it.');
    }
    let repository = row.change.repository;
    if (kind === 'issue') repository = row.change.issue?.repository ?? null;
    if (!repository) throw new ConflictException('This submission names no repository to check.');
    const thread = await this.github.thread(repository, kind, number);
    const checkedAt = new Date();
    if (!thread) {
      return this.noted(row, { lastCheckedAt: checkedAt, error: 'GitHub has no ' + threadLabels[kind] + ' at ' + row.receipt?.url + '.' });
    }
    const outcome = threadOutcome(kind, thread);
    const moved = outcome.state !== row.state || await this.askedAgain(row, outcome);
    if (!moved) return this.noted(row, { lastCheckedAt: checkedAt, error: null });
    return this.transition(row, { state: outcome.state, lastCheckedAt: checkedAt, error: null }, 'checked',
      { from: row.state, reason: outcome.reason, url: outcome.url });
  }

  private checkListing(row: SubmissionRow) {
    const name = row.change.registry?.name;
    if (name) return this.checkRegistry(row, name);
    const url = row.receipt?.url;
    if (!url) throw new ConflictException('This submission names no listing to check.');
    return this.checkPage(row, url);
  }

  // What the listing page gave the product at the last check that recorded it.
  private async recordedReading(row: SubmissionRow) {
    const [last] = await this.db.select({ detail: submissionEvents.detail }).from(submissionEvents)
      .where(and(eq(submissionEvents.submissionId, row.id), inArray(submissionEvents.kind, ['checked', 'linked'])))
      .orderBy(desc(submissionEvents.createdAt), desc(submissionEvents.id)).limit(1);
    return last?.detail;
  }

  // A listing that shows the product is listed. One that showed it and went away is removed. A page listing also
  // records the link it gives the product and whether search engines may index it, again whenever either changes.
  private async moveListing(row: SubmissionRow, shown: boolean, reason: string, url: string, checkedAt: Date,
    reading: ListingReading = {}) {
    let state: SubmissionState = 'removed';
    if (shown) state = 'listed';
    const checked = { lastCheckedAt: checkedAt, error: null };
    const { link, indexable } = reading;
    if (state === row.state) {
      if (link === undefined) return this.noted(row, checked);
      const recorded = await this.recordedReading(row);
      if (sameReading(recorded, reading)) return this.noted(row, checked);
      return this.transition(row, checked, 'linked', { url, link, indexable });
    }
    const values = { state, ...checked };
    const detail: Record<string, unknown> = { from: row.state, reason, url };
    if (link !== undefined) detail.link = link;
    if (indexable !== undefined) detail.indexable = indexable;
    if (shown) return this.transition(row, values, 'checked', detail);
    const removal = { projectId: row.projectId, submissionId: row.id, destinationId: row.destinationId, url, reason,
      observedAt: checkedAt };
    return this.transition(row, values, 'checked', detail, tx => recordRemoval(tx, removal));
  }

  // Reads the registry's latest version of the published server. Every call is a GET.
  private async checkRegistry(row: SubmissionRow, name: string) {
    const listing = await this.registry.listing(name);
    const checkedAt = new Date();
    const active = listing !== null && listing.status !== 'deleted';
    if (row.state === 'sent' && !active) {
      return this.noted(row, { lastCheckedAt: checkedAt, error: 'The registry does not list ' + name + ' yet.' });
    }
    return this.moveListing(row, active, listing?.status ?? 'missing', mcpListingUrl(name), checkedAt);
  }

  // Reads the listing page on the destination's own site. Every call is a GET.
  private async checkPage(row: SubmissionRow, url: string) {
    const site = this.siteOf(row.destinationId);
    if (!site) throw new ConflictException('This destination has no site to read the listing from.');
    const product = await this.profiles.listingTerms(row.projectId);
    const page = await this.listings.page(url, site, product.terms, product.addresses);
    const checkedAt = new Date();
    if (page.state === 'unreadable') {
      return this.noted(row, { lastCheckedAt: checkedAt, error: 'Pinler could not read the listing page. It tries again later.' });
    }
    const unmentioned = page.state === 'found' && !page.mentions;
    if (unmentioned) {
      return this.noted(row, { lastCheckedAt: checkedAt, error: 'The listing page does not mention ' + product.name + '.' });
    }
    const shown = page.state === 'found';
    if (row.state === 'sent' && !shown) {
      return this.noted(row, { lastCheckedAt: checkedAt, error: 'The listing page does not exist yet.' });
    }
    let reason = 'missing';
    if (shown) reason = 'shown';
    return this.moveListing(row, shown, reason, url, checkedAt, page);
  }

  // While the entry needs the person, a newer comment or a request for changes moves the link to what they must answer.
  private async askedAgain(row: SubmissionRow, outcome: ThreadOutcome) {
    if (outcome.state !== 'needs_you') return false;
    const [last] = await this.db.select({ detail: submissionEvents.detail }).from(submissionEvents)
      .where(and(eq(submissionEvents.submissionId, row.id), eq(submissionEvents.kind, 'checked')))
      .orderBy(desc(submissionEvents.createdAt), desc(submissionEvents.id)).limit(1);
    const sameUrl = last?.detail.url === outcome.url;
    const sameReason = last?.detail.reason === outcome.reason;
    return !sameUrl || !sameReason;
  }

  async check(tenant: string, projectId: string, submissionId: string) {
    const row = await this.row(tenant, projectId, submissionId);
    if (!followedStates(row.receipt).includes(row.state)) throw new ConflictException('Only a sent entry can be checked.');
    return this.checkRow(row);
  }

  // Two API processes never take the same entry at once: the claim stamps it before the work starts.
  private claim(where: SQL | undefined, limit: number) {
    return this.db.transaction(async tx => {
      const rows = await tx.select().from(submissions).where(where)
        .orderBy(sql`${submissions.lastCheckedAt} asc nulls first`).limit(limit).for('update', { skipLocked: true });
      if (!rows.length) return rows;
      await tx.update(submissions).set({ lastCheckedAt: new Date() }).where(inArray(submissions.id, rows.map(row => row.id)));
      return rows;
    });
  }

  claimDue(limit: number, checkedBefore: Date) {
    const due = or(isNull(submissions.lastCheckedAt), lt(submissions.lastCheckedAt, checkedBefore));
    const threads = and(inArray(submissions.state, followed), sql`${submissions.receipt}->>'kind' in ('pull-request', 'issue')`);
    const listings = and(inArray(submissions.state, followedListing), sql`${submissions.receipt}->>'kind' = 'listing'`);
    return this.claim(and(or(threads, listings), due), limit);
  }

  // A claim lasts two minutes, so a send cut short by a restart is taken up again.
  claimSending(limit: number) {
    const free = or(isNull(submissions.lastCheckedAt), lt(submissions.lastCheckedAt, new Date(Date.now() - sendLeaseMs)));
    return this.claim(and(eq(submissions.state, 'sending'), free), limit);
  }

  // Pinler opens the pull request with the workspace's GitHub account, only for an entry the person approved.
  async requestSend(tenant: string, projectId: string, submissionId: string) {
    const row = await this.row(tenant, projectId, submissionId);
    if (row.state === 'sending') return this.view(row);
    const retrying = row.state === 'uncertain';
    const sendable = row.state === 'approved' || retrying;
    if (!sendable) throw new ConflictException('Approve the entry before sending it.');
    if (row.change.automation !== 'automatic') {
      throw new ConflictException('This list asks contributors to open their own pull request or issue. Send it from your agent or by hand.');
    }
    if (row.change.method !== 'github-pull-request') {
      throw new ConflictException('Pinler sends pull requests only. Publish this entry from your agent or by hand.');
    }
    const account = await this.connection.credentials(tenant);
    if (!account) throw new ConflictException('Connect a GitHub account under Workspace providers before sending.');
    if (!retrying) await this.checkPace(account.login);
    return this.transition(row, { state: 'sending', error: null, lastCheckedAt: null }, 'send-requested', { login: account.login });
  }

  // One new entry a day per GitHub account by default, so the lists never see a burst from one person.
  private async checkPace(login: string) {
    const since = new Date(Date.now() - 86_400_000);
    const [sent] = await this.db.select({ total: count() }).from(submissionEvents).where(and(
      eq(submissionEvents.kind, 'send-requested'), sql`${submissionEvents.detail}->>'login' = ${login}`,
      gte(submissionEvents.createdAt, since)));
    const limit = sendsPerDay();
    if ((sent?.total ?? 0) < limit) return;
    throw new ConflictException('This GitHub account reached its limit of new entries: ' + limit + ' in 24 hours. '
      + 'Pinler paces new entries so a list never sees a burst from one person. Send this one tomorrow.');
  }

  private async sendRequestedAt(submissionId: string) {
    const [event] = await this.db.select({ createdAt: submissionEvents.createdAt }).from(submissionEvents)
      .where(and(eq(submissionEvents.submissionId, submissionId), eq(submissionEvents.kind, 'send-requested')))
      .orderBy(desc(submissionEvents.createdAt)).limit(1);
    return event?.createdAt ?? new Date();
  }

  // Looks on GitHub for what an earlier attempt opened before doing anything, so a repeated send never opens a second one.
  async sendRow(row: SubmissionRow) {
    const [project] = await this.db.select({ tenant: projects.tenant }).from(projects).where(eq(projects.id, row.projectId));
    const account = project ? await this.connection.credentials(project.tenant) : null;
    if (!project || !account) {
      return this.transition(row, { state: 'approved', error: 'The GitHub account was disconnected before the entry went out. '
        + 'Connect it again, then send.' }, 'send-stopped', {});
    }
    const requestedAt = await this.sendRequestedAt(row.id);
    const target = { change: row.change, branch: sendBranch(row.change, row.id), requestedAt };
    try {
      const found = await findSent(this.account, account.token, account.login, target);
      if (found) return await this.markSent(row, found, account.login);
      const profile = await this.profiles.read(project.tenant, row.projectId);
      const playbook = this.destinations.playbook(row.destinationId);
      const draft = { section: row.section, entry: row.entryOverride };
      const built = await this.build(playbook, profile, draft);
      if (built.hash !== row.approvedHash) {
        return await this.storeBuilt(row, { draft, built, playbook, profile }, 'changed',
          'The list changed since you approved this entry. Review it again.');
      }
      let original: string | null = null;
      if (playbook.target?.layout === 'markdown-list') original = built.file?.content ?? null;
      const written = built.write ? { ...built.write, original } : null;
      const receipt = await sendOnGitHub(this.account, account.token, target, written);
      return await this.markSent(row, receipt, account.login);
    } catch (error) {
      return this.sendFailed(row, error, requestedAt);
    }
  }

  private markSent(row: SubmissionRow, receipt: SendReceipt, login: string) {
    return this.transition(row, { state: 'sent', route: 'connection', receipt, error: null }, 'sent',
      { route: 'connection', receipt, login });
  }

  // A step that can be retried keeps the entry sending, up to five attempts. Anything else needs the person to look.
  private async sendFailed(row: SubmissionRow, error: unknown, requestedAt: Date) {
    let retry = error instanceof BadGatewayException;
    if (error instanceof GitHubStepError) retry = error.retry;
    let message = 'Sending stopped on an unexpected error.';
    if (error instanceof Error) message = error.message;
    const [failures] = await this.db.select({ total: count() }).from(submissionEvents).where(and(
      eq(submissionEvents.submissionId, row.id), eq(submissionEvents.kind, 'send-failed'),
      gte(submissionEvents.createdAt, requestedAt)));
    const exhausted = (failures?.total ?? 0) + 1 >= sendAttempts;
    const keepTrying = retry && !exhausted;
    const state: SubmissionState = keepTrying ? 'sending' : 'uncertain';
    return this.transition(row, { state, error: message }, 'send-failed', { message, retry });
  }

  // A sent entry stays open on the destination, so withdrawing it here would free the list for a second entry.
  async withdraw(tenant: string, projectId: string, submissionId: string) {
    const row = await this.row(tenant, projectId, submissionId);
    if (row.receipt) {
      throw new ConflictException('This entry was already sent. Close it on the destination, '
        + 'and Pinler records it as closed at its next check.');
    }
    return this.close(tenant, projectId, submissionId, withdrawable, 'withdrawn');
  }

  skip(tenant: string, projectId: string, submissionId: string) {
    return this.close(tenant, projectId, submissionId, ['draft'], 'skipped');
  }

  // Every entry of the project, oldest first, with when it was sent and since when it is in its state.
  async report(tenant: string, projectId: string, page: Page) {
    await this.profiles.find(tenant, projectId);
    return this.reportRows(projectId, page);
  }

  // Reads no access of its own: callers check the workspace, a share link or a badge first. A state keeps its entries only.
  async reportRows(projectId: string, page: Page, state?: SubmissionState) {
    const scope = [eq(submissions.projectId, projectId)];
    if (state) scope.push(eq(submissions.state, state));
    const rows = await this.db.select().from(submissions).where(and(...scope))
      .orderBy(submissions.createdAt, submissions.id).limit(page.limit).offset(page.offset);
    if (!rows.length) return [];
    const events = await this.db.select({ submissionId: submissionEvents.submissionId, kind: submissionEvents.kind,
      state: submissionEvents.state, createdAt: submissionEvents.createdAt, detail: submissionEvents.detail })
      .from(submissionEvents)
      .where(inArray(submissionEvents.submissionId, rows.map(row => row.id)))
      .orderBy(submissionEvents.createdAt, submissionEvents.id);
    const byEntry = new Map<string, typeof events>();
    for (const event of events) {
      const list = byEntry.get(event.submissionId) ?? [];
      list.push(event);
      byEntry.set(event.submissionId, list);
    }
    return rows.map(row => reportRow(row, byEntry.get(row.id) ?? [], this.view(row).destination));
  }

  async summary(tenant: string, projectId: string) {
    const profile = await this.profiles.find(tenant, projectId);
    const rows = await this.db.select({ state: submissions.state, total: count() }).from(submissions)
      .where(eq(submissions.projectId, projectId)).groupBy(submissions.state);
    const total = (...states: SubmissionState[]) => rows.filter(row => states.includes(row.state))
      .reduce((sum, row) => sum + Number(row.total), 0);
    const open = await this.db.select({ total: count() }).from(submissions).where(and(eq(submissions.projectId, projectId),
      notInArray(submissions.state, [...closedSubmissionStates])));
    return {
      prepared: total('draft', 'approved'), sending: total('sending', 'uncertain'), needsYou: total('needs_you'),
      sent: total('sent'), accepted: total('accepted'), listed: total('listed'),
      closed: total(...closedSubmissionStates), open: Number(open[0]?.total ?? 0),
      ownSite: await this.ownSiteFigures(projectId, profile?.websiteUrl ?? null),
    };
  }

  private async firstSentAt(projectId: string) {
    const [first] = await this.db.select({ at: min(submissionEvents.createdAt) }).from(submissionEvents)
      .innerJoin(submissions, eq(submissions.id, submissionEvents.submissionId))
      .where(and(eq(submissions.projectId, projectId), eq(submissionEvents.kind, 'sent')));
    return first?.at ?? null;
  }

  // The site listings link to, measured before the first entry went out and now, so the person sees what the listings changed.
  async ownSiteFigures(projectId: string, websiteUrl: string | null) {
    const [project] = await this.db.select({ domain: projects.domain }).from(projects).where(eq(projects.id, projectId));
    const projectSite = targetSite(project?.domain);
    const site = targetSite(websiteUrl) ?? projectSite;
    if (!site) return null;
    const sites = new Set([site]);
    const unmeasured = { referringDomains: null, monthlyVisits: null };
    const latest = await siteMetrics(this.db, projectId, sites, { projectSite });
    const firstSentAt = await this.firstSentAt(projectId);
    if (!firstSentAt) return { site, firstSentAt, before: null, latest: latest.get(site) ?? unmeasured };
    const before = await siteMetrics(this.db, projectId, sites, { projectSite, until: firstSentAt });
    return { site, firstSentAt, before: before.get(site) ?? unmeasured, latest: latest.get(site) ?? unmeasured };
  }
}
