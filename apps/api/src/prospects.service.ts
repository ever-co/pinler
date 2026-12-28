import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, desc, eq, inArray, ne, sql } from 'drizzle-orm';
import type { Observation } from '@ever-pinler/providers';
import { pageFindings, type PageFindings } from './buyer-questions.js';
import { BuyerQuestionsService, productTerms } from './buyer-questions.service.js';
import { ResearchDatabase } from './database.js';
import type { BlockDomainsDto, ImportProspectsDto, OutreachTargetingDto, UpdateProspectDto } from './dto.js';
import { ListingReader } from './listing-reader.js';
import { skipOpenPitches } from './pitch-closing.js';
import { ProductProfilesService } from './product-profiles.service.js';
import {
  addOlderReasons, bareHost, blockedBy, hostMatches, importedAddress, isSiteAddress, leftOutByTargeting, mergeReasons,
  pageLanguage, pageTitle, prospectAddress, prospectLimits, prospectReasons, prospectStates, readingReasons,
  readsAsList, shortlistProblem, siteAddress, targetedReasons, targetingSkipReasons, type ProspectReading,
  type ProspectReason, type ProspectReasonKind, type ProspectState,
} from './prospects.js';
import { ResearchService, stableJson, type Page } from './research.service.js';
import { mentionProspects, outreachSettings, runs } from './schema.js';

const sourceCapabilities = ['link-gap', 'rank'];
const sourceRunLimit = 200;
const refreshLimit = 1000;
const insertBatch = 200;
const languagePattern = /^[a-z]{2,3}$/;

type Project = Awaited<ReturnType<ResearchService['project']>>;
type ProspectRow = typeof mentionProspects.$inferSelect;
type SettingsRow = typeof outreachSettings.$inferSelect;
type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];

interface Candidate {
  address: string;
  host: string;
  title: string | null;
  reasons: ProspectReason[];
  reading: ProspectReading | null;
}

interface SourceRun {
  id: string;
  capability: string;
  input: Record<string, unknown>;
  observations: Observation[];
}

interface ExcludedSites {
  own: string[];
  competitors: string[];
}

interface SiteRefusal {
  reason: string;
  blocked: boolean;
}

// A blocked site, the project's own site and a saved competitor's site are never prospects.
function siteRefusal(host: string, blocked: string[], excluded: ExcludedSites): SiteRefusal | null {
  const blockedSite = blockedBy(host, blocked);
  if (blockedSite) return { reason: 'You blocked ' + blockedSite + '.', blocked: true };
  const own = excluded.own.some(site => hostMatches(host, site));
  if (own) return { reason: 'Your own site.', blocked: false };
  const competing = excluded.competitors.some(site => hostMatches(host, site));
  if (competing) return { reason: "A saved competitor's site.", blocked: false };
  return null;
}

function refusedMove(refusal: SiteRefusal, state: ProspectState) {
  if (refusal.blocked) return refusal.reason + ' Unblock it first.';
  if (state === 'skipped') return refusal.reason + ' Leave it skipped.';
  return refusal.reason + ' Skip it instead.';
}

function countOf(count: number, one: string, many: string) {
  if (count === 1) return count + ' ' + one;
  return count + ' ' + many;
}

function prospectView(row: ProspectRow) {
  return { id: row.id, address: row.address, host: row.host, site: isSiteAddress(row.address), title: row.title,
    state: row.state, skipReason: row.skipReason, reasons: row.reasons, reading: row.reading ?? null,
    createdAt: row.createdAt.toISOString(), updatedAt: row.updatedAt.toISOString() };
}

function settingsView(row: SettingsRow | undefined) {
  if (!row) return { revision: 0, skipReasons: [], languages: [], blockedDomains: [], updatedAt: null };
  return { revision: row.revision, skipReasons: targetingSkipReasons(row.skipReasons), languages: row.languages,
    blockedDomains: row.blockedDomains, updatedAt: row.updatedAt.toISOString() };
}

function unique(values: string[]) {
  return [...new Set(values)];
}

// A reading of the cited page carries no language, so a newer one keeps the language an older reading found.
function newer(kept: ProspectReading | null, incoming: ProspectReading | null) {
  if (!incoming) return kept;
  if (!kept) return incoming;
  const incomingLater = new Date(incoming.checkedAt).getTime() > new Date(kept.checkedAt).getTime();
  if (!incomingLater) return kept;
  if (incoming.language === null && kept.language !== null) return { ...incoming, language: kept.language };
  return incoming;
}

// What a candidate brings to a known prospect, and whether that changes it.
function mergedProspect(row: ProspectRow, candidate: Candidate) {
  const reading = newer(row.reading ?? null, candidate.reading);
  const reasons = readingReasons(mergeReasons(row.reasons, candidate.reasons), reading);
  const title = row.title ?? candidate.title;
  const sameReasons = stableJson(reasons) === stableJson(row.reasons);
  const sameReading = stableJson(reading) === stableJson(row.reading);
  const sameTitle = title === row.title;
  const changed = !(sameReasons && sameReading && sameTitle);
  return { values: { reasons, reading, title }, changed };
}

function text(value: unknown) {
  if (typeof value !== 'string') return null;
  const trimmed = value.trim();
  if (!trimmed) return null;
  return trimmed;
}

// Answers label a source without a title with its site, which is no title at all.
function answerTitle(title: string | null, host: string) {
  if (!title) return null;
  if (bareHost(title) === host) return null;
  return title;
}

function linkGapDetail(observation: Observation, competitor: string | null) {
  const linked = 'Links to ' + (competitor ?? 'a competitor');
  const backlinks = typeof observation.value === 'number' ? observation.value : null;
  if (backlinks === null) return linked + ', not to you';
  return linked + ' (' + countOf(backlinks, 'link', 'links') + '), not to you';
}

// A search result says where the page ranks, never whether it names the product: only a reading of the page says that.
function rankingDetail(observation: Observation, keyword: string | null) {
  const position = typeof observation.value === 'number' ? observation.value : null;
  const parts = ['Ranks'];
  if (position !== null) parts.push(String(position));
  if (keyword) parts.push('for "' + keyword + '"');
  if (parts.length === 1) parts.push('in the search results');
  return parts.join(' ');
}

function domainHosts(domains: string[]) {
  const hosts: string[] = [];
  for (const item of domains) {
    const found = importedAddress(item);
    if (!found) throw new BadRequestException('Give each domain as its site, such as example.com.');
    hosts.push(found.host);
  }
  return hosts;
}

export function prospectState(value?: string) {
  if (value === undefined) return null;
  const state = prospectStates.find(item => item === value);
  if (!state) throw new BadRequestException('Give state as open, shortlisted or skipped.');
  return state;
}

export function prospectReason(value?: string) {
  if (value === undefined) return null;
  const reason = prospectReasons.find(item => item === value);
  if (!reason) throw new BadRequestException('Give reason as ' + prospectReasons.join(', ') + '.');
  return reason;
}

export function prospectHost(value?: string) {
  if (value === undefined) return null;
  const found = importedAddress(value);
  if (!found) throw new BadRequestException('Give host as a site, such as example.com.');
  return found.host;
}

@Injectable()
export class ProspectsService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(BuyerQuestionsService) private readonly questions: BuyerQuestionsService,
    @Inject(ProductProfilesService) private readonly profiles: ProductProfilesService,
    @Inject(ListingReader) private readonly reader: ListingReader) {}

  private get db() {
    return this.storage.db;
  }

  private async settingsRow(projectId: string) {
    const [row] = await this.db.select().from(outreachSettings).where(eq(outreachSettings.projectId, projectId));
    return row;
  }

  private async row(projectId: string, id: string) {
    const [row] = await this.db.select().from(mentionProspects)
      .where(and(eq(mentionProspects.projectId, projectId), eq(mentionProspects.id, id)));
    if (!row) throw new NotFoundException('This prospect is not in this project.');
    return row;
  }

  // The project's own sites and its saved competitors: never prospects, since nobody pitches them for a mention.
  private async excludedSites(tenant: string, project: Project): Promise<ExcludedSites> {
    const profile = await this.profiles.find(tenant, project.id);
    const terms = productTerms(project, profile);
    const competitors = await this.questions.competitors(project.id);
    return { own: terms.hosts, competitors };
  }

  private async citedCandidates(tenant: string, projectId: string) {
    const pages = await this.questions.otherSitePages(tenant, projectId);
    const candidates: Candidate[] = [];
    for (const page of pages) {
      const found = prospectAddress(page.url);
      if (!found) continue;
      const reasons: ProspectReason[] = [{ kind: 'cited',
        detail: 'Answers cite it for ' + countOf(page.questionCount, 'buyer question', 'buyer questions'),
        runId: page.evidence.runId, observation: page.evidence.observation }];
      let reading: ProspectReading | null = null;
      // A cited http page was never read, so its check says nothing about the https address the prospect keeps.
      const readAsCited = page.url.startsWith('https:');
      if (page.check && readAsCited) reading = { ...page.check, language: null };
      candidates.push({ ...found, title: answerTitle(page.title, found.host), reasons, reading });
    }
    return candidates;
  }

  // Each kind of run has its own limit, so many recent rank runs never hide the link gap runs.
  private async sourceRuns(projectId: string): Promise<SourceRun[]> {
    const found: SourceRun[] = [];
    for (const capability of sourceCapabilities) {
      const latest = await this.db.select({ id: runs.id, capability: runs.capability, input: runs.input,
        observations: runs.observations }).from(runs).where(and(eq(runs.projectId, projectId),
        eq(runs.status, 'completed'), eq(runs.capability, capability))).orderBy(desc(runs.createdAt))
        .limit(sourceRunLimit);
      found.push(...latest);
    }
    return found;
  }

  private runCandidates(run: SourceRun) {
    const candidates: Candidate[] = [];
    const keyword = text(run.input.keyword);
    run.observations.forEach((observation, index) => {
      const linkGap = run.capability === 'link-gap' && observation.kind === 'link-gap';
      if (linkGap) {
        const found = importedAddress(String(observation.label ?? ''));
        if (!found) return;
        const competitor = text(observation.details?.competitor);
        const reason: ProspectReason = { kind: 'link-gap', detail: linkGapDetail(observation, competitor),
          runId: run.id, observation: index, subject: competitor };
        candidates.push({ address: siteAddress(found.host), host: found.host, title: null, reasons: [reason],
          reading: null });
        return;
      }
      const ranking = run.capability === 'rank' && observation.kind === 'organic-result';
      if (!ranking || !readsAsList(String(observation.label ?? ''))) return;
      const found = prospectAddress(observation.url ?? '');
      if (!found) return;
      const reason: ProspectReason = { kind: 'ranking-list', detail: rankingDetail(observation, keyword), runId: run.id,
        observation: index, subject: keyword };
      candidates.push({ ...found, title: String(observation.label), reasons: [reason], reading: null });
    });
    return candidates;
  }

  // Adds new prospects and merges reasons into known ones. A prospect already shortlisted or skipped keeps its state.
  private async store(projectId: string, candidates: Map<string, Candidate>) {
    const addresses = [...candidates.keys()];
    const known = new Map<string, ProspectRow>();
    for (let start = 0; start < addresses.length; start += insertBatch) {
      const batch = addresses.slice(start, start + insertBatch);
      const rows = await this.db.select().from(mentionProspects).where(and(eq(mentionProspects.projectId, projectId),
        inArray(mentionProspects.address, batch)));
      for (const row of rows) known.set(row.address, row);
    }
    const fresh: (typeof mentionProspects.$inferInsert)[] = [];
    let updated = 0;
    for (const candidate of candidates.values()) {
      const row = known.get(candidate.address);
      if (!row) {
        fresh.push({ projectId, address: candidate.address, host: candidate.host, title: candidate.title,
          reasons: readingReasons(candidate.reasons, candidate.reading), reading: candidate.reading });
        continue;
      }
      // A prospect only gains reasons and newer readings, so one that held what the candidate brings still holds it.
      if (!mergedProspect(row, candidate).changed) continue;
      const saved = await this.mergeLocked(row.id, candidate);
      if (saved) updated += 1;
    }
    const added = await this.insertUnblocked(projectId, fresh);
    return { added, updated };
  }

  // The blocked sites are read again under the lock a block takes, so a site blocked while the candidates were gathered
  // is not added, and one blocked just after finds the new prospects to skip.
  private async insertUnblocked(projectId: string, fresh: (typeof mentionProspects.$inferInsert)[]) {
    if (!fresh.length) return 0;
    return this.db.transaction(async tx => {
      const settings = await this.lockedSettings(tx, projectId);
      const blocked = settings?.blockedDomains ?? [];
      const allowed = fresh.filter(item => !blockedBy(item.host, blocked));
      let added = 0;
      for (let start = 0; start < allowed.length; start += insertBatch) {
        const inserted = await tx.insert(mentionProspects).values(allowed.slice(start, start + insertBatch))
          .onConflictDoNothing().returning({ id: mentionProspects.id });
        added += inserted.length;
      }
      return added;
    });
  }

  // The row is read again under a lock, so a reading or a reason written since the refresh looked at it is kept.
  private async mergeLocked(id: string, candidate: Candidate) {
    return this.db.transaction(async tx => {
      const [row] = await tx.select().from(mentionProspects).where(eq(mentionProspects.id, id)).for('update');
      if (!row) return false;
      const merged = mergedProspect(row, candidate);
      if (!merged.changed) return false;
      await tx.update(mentionProspects).set({ ...merged.values, updatedAt: new Date() })
        .where(eq(mentionProspects.id, id));
      return true;
    });
  }

  // Gathers prospects from what the project already holds: the pages its answers cite, its link gap runs and its
  // organic results. Nothing is collected or paid for here.
  async refresh(tenant: string, projectId: string) {
    const project = await this.research.project(tenant, projectId);
    const settings = await this.settingsRow(projectId);
    const skippedReasons = targetingSkipReasons(settings?.skipReasons ?? []);
    const blocked = settings?.blockedDomains ?? [];
    const excluded = await this.excludedSites(tenant, project);
    const found = await this.citedCandidates(tenant, projectId);
    for (const run of await this.sourceRuns(projectId)) found.push(...this.runCandidates(run));
    const candidates = new Map<string, Candidate>();
    for (const candidate of found) {
      if (siteRefusal(candidate.host, blocked, excluded)) continue;
      const reasons = targetedReasons(candidate.reasons, skippedReasons);
      if (!reasons.length) continue;
      const known = candidates.get(candidate.address);
      if (known) {
        known.reasons = addOlderReasons(known.reasons, reasons);
        known.title ??= candidate.title;
        known.reading = newer(known.reading, candidate.reading);
        continue;
      }
      if (candidates.size >= refreshLimit) continue;
      candidates.set(candidate.address, { ...candidate, reasons });
    }
    const stored = await this.store(projectId, candidates);
    const leftOut = await this.leaveOutUntargeted(projectId, skippedReasons);
    return { ...stored, leftOut };
  }

  // An open prospect found only for reasons the targeting now leaves out is skipped, with the reason said.
  private async leaveOutUntargeted(projectId: string, skippedReasons: string[]) {
    if (!skippedReasons.length) return 0;
    const open = await this.db.select({ id: mentionProspects.id, reasons: mentionProspects.reasons })
      .from(mentionProspects).where(and(eq(mentionProspects.projectId, projectId), eq(mentionProspects.state, 'open')));
    const untargeted = open.filter(row => leftOutByTargeting(row.reasons, skippedReasons)).map(row => row.id);
    if (!untargeted.length) return 0;
    const stillOpen = and(inArray(mentionProspects.id, untargeted), eq(mentionProspects.state, 'open'));
    const reason = 'Left out by your targeting.';
    const skipped = await this.db.transaction(async tx => {
      const rows = await tx.update(mentionProspects).set({ state: 'skipped', skipReason: reason, updatedAt: new Date() })
        .where(stillOpen).returning({ id: mentionProspects.id });
      await skipOpenPitches(tx, rows.map(row => row.id), reason);
      return rows;
    });
    return skipped.length;
  }

  async list(tenant: string, projectId: string, filters: { state: ProspectState | null; reason: ProspectReasonKind | null;
    host: string | null }, page: Page) {
    await this.research.project(tenant, projectId);
    const conditions = [eq(mentionProspects.projectId, projectId)];
    if (filters.state) conditions.push(eq(mentionProspects.state, filters.state));
    if (filters.reason) {
      conditions.push(sql`${mentionProspects.reasons} @> ${JSON.stringify([{ kind: filters.reason }])}::jsonb`);
    }
    if (filters.host) conditions.push(eq(mentionProspects.host, filters.host));
    const where = and(...conditions);
    const [counted] = await this.db.select({ total: sql<number>`count(*)::int` }).from(mentionProspects).where(where);
    const rows = await this.db.select().from(mentionProspects).where(where)
      .orderBy(sql`jsonb_array_length(${mentionProspects.reasons}) desc`, desc(mentionProspects.updatedAt),
        mentionProspects.address)
      .limit(page.limit).offset(page.offset);
    const states = await this.db.select({ state: mentionProspects.state, count: sql<number>`count(*)::int` })
      .from(mentionProspects).where(eq(mentionProspects.projectId, projectId)).groupBy(mentionProspects.state);
    const counts = { open: 0, shortlisted: 0, skipped: 0 };
    for (const item of states) counts[item.state] = item.count;
    return { total: counted?.total ?? 0, limit: page.limit, offset: page.offset, counts,
      prospects: rows.map(prospectView) };
  }

  async get(tenant: string, projectId: string, id: string) {
    await this.research.project(tenant, projectId);
    return prospectView(await this.row(projectId, id));
  }

  async update(tenant: string, projectId: string, id: string, input: UpdateProspectDto) {
    const project = await this.research.project(tenant, projectId);
    const row = await this.row(projectId, id);
    if (input.state === 'skipped') {
      const reason = input.skipReason?.trim();
      if (!reason) throw new BadRequestException('Say in a few words why you skip it, such as "Not about salons".');
      return this.skip(row.id, reason);
    }
    const excluded = await this.excludedSites(tenant, project);
    if (input.state === 'shortlisted') return this.shortlist(row, excluded);
    return this.reopen(row, excluded);
  }

  private async skip(id: string, reason: string) {
    const saved = await this.db.transaction(async tx => {
      const [updated] = await tx.update(mentionProspects).set({ state: 'skipped', skipReason: reason,
        updatedAt: new Date() }).where(eq(mentionProspects.id, id)).returning();
      await skipOpenPitches(tx, [id], reason);
      return updated!;
    });
    return prospectView(saved);
  }

  // Shared with the lock a block takes, so a site blocked meanwhile is either refused here or skipped by the block.
  private async lockedSettings(tx: Transaction, projectId: string) {
    const [row] = await tx.select().from(outreachSettings).where(eq(outreachSettings.projectId, projectId))
      .for('share');
    return row;
  }

  private refuseExcluded(row: ProspectRow, settings: SettingsRow | undefined, excluded: ExcludedSites) {
    const refusal = siteRefusal(row.host, settings?.blockedDomains ?? [], excluded);
    if (refusal) throw new ConflictException(refusedMove(refusal, row.state));
  }

  private async reopen(row: ProspectRow, excluded: ExcludedSites) {
    const saved = await this.db.transaction(async tx => {
      const settings = await this.lockedSettings(tx, row.projectId);
      this.refuseExcluded(row, settings, excluded);
      const [updated] = await tx.update(mentionProspects).set({ state: 'open', skipReason: null,
        updatedAt: new Date() }).where(eq(mentionProspects.id, row.id)).returning();
      return updated!;
    });
    return prospectView(saved);
  }

  // One shortlisted address per site, so a site gets one pitch. The rows of the site are locked while this is checked.
  private async shortlist(row: ProspectRow, excluded: ExcludedSites) {
    const saved = await this.db.transaction(async tx => {
      const site = await tx.select().from(mentionProspects).where(and(eq(mentionProspects.projectId, row.projectId),
        eq(mentionProspects.host, row.host))).for('update');
      const settings = await this.lockedSettings(tx, row.projectId);
      this.refuseExcluded(row, settings, excluded);
      const problem = shortlistProblem(row.reading ?? null, settings?.languages ?? []);
      if (problem) throw new ConflictException(problem);
      const other = site.find(item => item.id !== row.id && item.state === 'shortlisted');
      if (other) {
        throw new ConflictException('Another address of ' + row.host + ' is already shortlisted: ' + other.address
          + '. Keep one per site, so the site gets one pitch.');
      }
      const [updated] = await tx.update(mentionProspects).set({ state: 'shortlisted', skipReason: null,
        updatedAt: new Date() }).where(eq(mentionProspects.id, row.id)).returning();
      return updated!;
    });
    return prospectView(saved);
  }

  // Reads the prospect from its own site only, and keeps whether it is live, its language, and what it says about the
  // product and the saved competitors.
  async check(tenant: string, projectId: string, id: string) {
    const project = await this.research.project(tenant, projectId);
    const row = await this.row(projectId, id);
    const profile = await this.profiles.find(tenant, projectId);
    const competitors = await this.questions.competitors(projectId);
    const read = await this.reader.document(row.address, new URL(row.address).origin);
    let findings: PageFindings = { linksProduct: false, mentionsProduct: false, competitorsLinked: [],
      competitorsMentioned: [] };
    let language: string | null = null;
    let readTitle: string | null = null;
    if (read.state === 'found') {
      findings = pageFindings(read.body, read.url, productTerms(project, profile), competitors);
      language = pageLanguage(read.body);
      readTitle = pageTitle(read.body);
    }
    const reading: ProspectReading = { state: read.state, ...findings, language, checkedAt: new Date().toISOString() };
    // The page takes a while to read, so the row is read again under a lock: a reason added meanwhile is kept.
    const saved = await this.db.transaction(async tx => {
      const [current] = await tx.select().from(mentionProspects).where(eq(mentionProspects.id, row.id)).for('update');
      if (!current) throw new NotFoundException('This prospect is not in this project.');
      const reasons = readingReasons(current.reasons, reading);
      const title = readTitle ?? current.title;
      const [updated] = await tx.update(mentionProspects).set({ reading, reasons, title, updatedAt: new Date() })
        .where(eq(mentionProspects.id, row.id)).returning();
      return updated!;
    });
    return prospectView(saved);
  }

  async import(tenant: string, projectId: string, input: ImportProspectsDto) {
    const project = await this.research.project(tenant, projectId);
    const settings = await this.settingsRow(projectId);
    const blocked = settings?.blockedDomains ?? [];
    const excluded = await this.excludedSites(tenant, project);
    const note = input.note?.trim();
    let detail = 'Added by hand';
    if (note) detail = note;
    const candidates = new Map<string, Candidate>();
    const refused: { line: string; reason: string }[] = [];
    for (const line of input.addresses) {
      const found = importedAddress(line);
      if (!found) {
        refused.push({ line, reason: 'Not a web address.' });
        continue;
      }
      const refusal = siteRefusal(found.host, blocked, excluded);
      if (refusal) {
        refused.push({ line, reason: refusal.reason });
        continue;
      }
      const reason: ProspectReason = { kind: 'imported', detail, runId: null, observation: null };
      candidates.set(found.address, { ...found, title: null, reasons: [reason], reading: null });
    }
    const stored = await this.store(projectId, candidates);
    return { ...stored, refused };
  }

  async settings(tenant: string, projectId: string) {
    await this.research.project(tenant, projectId);
    return settingsView(await this.settingsRow(projectId));
  }

  async saveTargeting(tenant: string, projectId: string, input: OutreachTargetingDto) {
    await this.research.project(tenant, projectId);
    const languages = unique(input.languages.map(item => item.trim().toLowerCase()));
    if (languages.some(item => !languagePattern.test(item))) {
      throw new BadRequestException('Give each language as its two or three letter code, such as en or fr.');
    }
    const skipReasons = unique(input.skipReasons);
    const stale = new ConflictException('The targeting changed since you opened it. Open it again, then save.');
    const saved = await this.db.transaction(async tx => {
      const [current] = await tx.select().from(outreachSettings).where(eq(outreachSettings.projectId, projectId))
        .for('update');
      const revision = current?.revision ?? 0;
      if (revision !== input.revision) throw stale;
      if (!current) {
        const [created] = await tx.insert(outreachSettings).values({ projectId, skipReasons, languages })
          .onConflictDoNothing().returning();
        if (!created) throw stale;
        return created;
      }
      const same = stableJson(current.skipReasons) === stableJson(skipReasons)
        && stableJson(current.languages) === stableJson(languages);
      if (same) return current;
      const [updated] = await tx.update(outreachSettings).set({ skipReasons, languages, revision: revision + 1,
        updatedAt: new Date() }).where(eq(outreachSettings.projectId, projectId)).returning();
      return updated!;
    });
    return settingsView(saved);
  }

  async blockedDomains(tenant: string, projectId: string) {
    await this.research.project(tenant, projectId);
    const row = await this.settingsRow(projectId);
    return { domains: row?.blockedDomains ?? [] };
  }

  // Blocking a site also skips its open and shortlisted prospects and their open pitches, so nobody is pitched on a
  // site the project refuses.
  async block(tenant: string, projectId: string, input: BlockDomainsDto) {
    await this.research.project(tenant, projectId);
    const hosts = domainHosts(input.domains);
    const saved = await this.db.transaction(async tx => {
      const [current] = await tx.select().from(outreachSettings).where(eq(outreachSettings.projectId, projectId))
        .for('update');
      const domains = unique([...(current?.blockedDomains ?? []), ...hosts]);
      if (domains.length > prospectLimits.blockedDomains) {
        throw new BadRequestException('Block at most 500 domains. Unblock some first.');
      }
      if (!current) {
        await tx.insert(outreachSettings).values({ projectId, blockedDomains: domains, revision: 0 }).onConflictDoUpdate({
          target: outreachSettings.projectId, set: { blockedDomains: domains, updatedAt: new Date() } });
      }
      if (current) {
        await tx.update(outreachSettings).set({ blockedDomains: domains, updatedAt: new Date() })
          .where(eq(outreachSettings.projectId, projectId));
      }
      return domains;
    });
    const skipped = await this.skipBlocked(projectId, hosts);
    return { domains: saved, skipped };
  }

  // One transaction per prospect: its skip and its pitches change together, and no two prospects are held at once.
  private async skipBlocked(projectId: string, hosts: string[]) {
    const active = await this.db.select({ id: mentionProspects.id, host: mentionProspects.host }).from(mentionProspects)
      .where(and(eq(mentionProspects.projectId, projectId), ne(mentionProspects.state, 'skipped')));
    let skipped = 0;
    for (const row of active) {
      const site = blockedBy(row.host, hosts);
      if (!site) continue;
      await this.skip(row.id, 'Blocked: ' + site + '.');
      skipped += 1;
    }
    return skipped;
  }

  async unblock(tenant: string, projectId: string, input: BlockDomainsDto) {
    await this.research.project(tenant, projectId);
    const hosts = domainHosts(input.domains);
    const domains = await this.db.transaction(async tx => {
      const [current] = await tx.select().from(outreachSettings).where(eq(outreachSettings.projectId, projectId))
        .for('update');
      const blocked = current?.blockedDomains ?? [];
      const kept = blocked.filter(item => !hosts.includes(item));
      if (current) {
        await tx.update(outreachSettings).set({ blockedDomains: kept, updatedAt: new Date() })
          .where(eq(outreachSettings.projectId, projectId));
      }
      return kept;
    });
    return { domains };
  }
}
