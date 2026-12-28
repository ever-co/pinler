import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, asc, count, desc, eq, inArray, ne, sql } from 'drizzle-orm';
import { ResearchDatabase } from './database.js';
import type { AddContentHeadlinesDto, ContentHeadlineUpdateDto, ContentSettingsDto, SuggestContentHeadlinesDto } from './dto.js';
import { briefMaxLength, firstMention, headlineFor, headlineMaxLength, openHeadlineLimit, slugFor, slugMaxLength, slugPattern,
  suggestionScore, textKey, words } from './content-rules.js';
import type { Page } from './research.service.js';
import { ResearchService } from './research.service.js';
import { contentHeadlines, contentSettings, contentWritingJobs, headlineStates, runs, type HeadlineEvidence,
  type HeadlineSource, type HeadlineState, type Observation } from './schema.js';

type HeadlineRow = typeof contentHeadlines.$inferSelect;
type SettingsRow = typeof contentSettings.$inferSelect;
export type ContentSettings = Omit<SettingsRow, 'createdAt' | 'updatedAt'> & { createdAt: Date | null; updatedAt: Date | null };
export interface NewHeadline {
  headline: string;
  slug: string;
  brief: string | null;
  keyword: string | null;
  origin: 'suggested' | 'added';
  evidence: HeadlineEvidence | null;
  source?: HeadlineSource | null;
  state: HeadlineState;
}
export interface Skipped { index: number; headline: string | null; code: string; reason: string }

const itemFields = new Set(['headline', 'slug', 'brief', 'keyword']);
// Refusals about the request itself rather than about the plan it would join.
const inputRefusals = new Set(['invalid-item', 'empty-headline', 'headline-too-long', 'brief-too-long', 'invalid-slug']);
const editable: HeadlineState[] = ['suggested', 'scheduled'];
const settingsFields = ['audience', 'cover', 'avoid', 'excludedCompetitors', 'language', 'paceCount', 'pacePeriod',
  'autopilot', 'nofollowExternalLinks', 'followedDomains', 'linkRefreshDays'] as const;
const isUniqueViolation = (error: unknown) => (error as { code?: string; cause?: { code?: string } })?.code === '23505'
  || (error as { cause?: { code?: string } })?.cause?.code === '23505';
export const keywordCapabilities = ['keywords', 'keyword-gap'];
const keywordKinds = new Set(['keyword', 'keyword-gap', 'keyword-suggestion']);
const suggestionRunLimit = 100;
const defaultSuggestionCount = 10;
const slugSuffixes = [2, 3, 4, 5, 6, 7, 8, 9];

export interface KeywordCandidate { evidence: HeadlineEvidence; score: number }

function numberOrNull(value: unknown) {
  if (typeof value !== 'number' || !Number.isFinite(value)) return null;
  return value;
}

function textOrNull(value: unknown) {
  if (typeof value !== 'string') return null;
  return value.trim() || null;
}

export function candidateFrom(runId: string, observation: Observation): KeywordCandidate | null {
  if (!keywordKinds.has(observation.kind) || typeof observation.label !== 'string') return null;
  const keyword = observation.label.trim().replace(/\s+/g, ' ');
  if (!keyword) return null;
  const details = observation.details ?? {};
  const evidence: HeadlineEvidence = { runId, kind: observation.kind, keyword, volume: numberOrNull(observation.value),
    difficulty: numberOrNull(details.difficulty), intent: textOrNull(details.intent),
    competitor: textOrNull(details.competitor), position: numberOrNull(details.position) };
  const score = suggestionScore(evidence);
  return { evidence: { ...evidence, score: Math.round(score * 100) / 100 }, score };
}

// Suggestions are a ranking, so they read best opportunity first. Every other list reads latest change first.
function listOrder(state: string | undefined) {
  if (state !== 'suggested') return [desc(contentHeadlines.updatedAt), desc(contentHeadlines.id)];
  return [sql`(${contentHeadlines.evidence}->>'score')::float desc nulls last`, asc(contentHeadlines.createdAt),
    asc(contentHeadlines.id)];
}

// The query's wording when the generated headline would be too long.
function suggestedHeadline(keyword: string, intent: string | null, language: string) {
  const worded = headlineFor(keyword, intent, language);
  if (worded.length <= headlineMaxLength) return worded;
  return keyword.charAt(0).toUpperCase() + keyword.slice(1);
}

function freeSlug(gate: HeadlineGate, headline: string) {
  const slug = slugFor(headline);
  if (!gate.slugInUse(slug)) return slug;
  const base = slug.slice(0, slugMaxLength - 2).replace(/-+$/, '');
  return slugSuffixes.map(suffix => base + '-' + suffix).find(candidate => !gate.slugInUse(candidate)) ?? null;
}

export function headlineView(row: HeadlineRow) {
  const { textKey: _, ...headline } = row;
  return headline;
}

// Where Pinler's own writing of a queued headline stands, so a failure stays visible on it.
function writingSummary(job: typeof contentWritingJobs.$inferSelect | null) {
  if (!job) return null;
  return { state: job.state, writerId: job.writerId, error: job.error, requestedAt: job.requestedAt };
}

function defaults(projectId: string): ContentSettings {
  return { projectId, revision: 0, audience: '', cover: [], avoid: [], excludedCompetitors: [], language: null,
    paceCount: 0, pacePeriod: 'week', autopilot: false, nofollowExternalLinks: false, followedDomains: [], linkRefreshDays: 0,
    linkRefreshDueAt: null, createdAt: null, updatedAt: null };
}

// Turning the scheduled reads on starts with a read right away. Turning them off clears the next one.
function firstScheduledRead(days: number) {
  if (days <= 0) return null;
  return new Date();
}

function optionalText(value: unknown) {
  if (value === undefined || value === null) return null;
  if (typeof value !== 'string') return undefined;
  return value.trim() || null;
}

type HeadlineCheck = Omit<Skipped, 'index'> | { value: NewHeadline };

// A headline a person or an agent adds, checked field by field and against the gate, which then counts it.
export function addedHeadline(item: Record<string, unknown>, gate: HeadlineGate): HeadlineCheck {
  const skip = (code: string, reason: string, headline: string | null = null) => ({ headline, code, reason });
  const unknown = Object.keys(item).find(field => !itemFields.has(field));
  if (unknown) return skip('invalid-item', 'Unknown field ' + unknown + '.');
  if (typeof item.headline !== 'string') return skip('empty-headline', 'Give each item a headline.');
  const headline = item.headline.trim().replace(/\s+/g, ' ');
  if (!textKey(headline)) return skip('empty-headline', 'Give the headline some words.', headline || null);
  if (headline.length > headlineMaxLength) {
    return skip('headline-too-long', 'Keep the headline within ' + headlineMaxLength + ' characters.', headline);
  }
  const brief = optionalText(item.brief);
  const keyword = optionalText(item.keyword);
  if (brief === undefined || keyword === undefined) return skip('invalid-item', 'Brief and keyword are text.', headline);
  if (brief && brief.length > briefMaxLength) {
    return skip('brief-too-long', 'Keep the brief within ' + briefMaxLength + ' characters.', headline);
  }
  const slug = item.slug === undefined ? slugFor(headline) : item.slug;
  const validSlug = typeof slug === 'string' && slug.length <= slugMaxLength && slugPattern.test(slug);
  if (!validSlug) {
    return skip('invalid-slug', 'Give a slug of lowercase letters, digits and single hyphens.', headline);
  }
  const refusal = gate.refusal(headline, slug);
  if (refusal) return skip(refusal.code, refusal.reason, headline);
  gate.accept(headline, slug);
  return { value: { headline, slug, brief, keyword: keyword?.slice(0, 200) ?? null, origin: 'added', evidence: null,
    state: 'scheduled' } };
}

// The checks every new headline meets, whoever proposes it.
export class HeadlineGate {
  private readonly keys = new Map<string, HeadlineRow>();
  private readonly slugs = new Set<string>();
  private readonly batchKeys = new Set<string>();
  private readonly batchSlugs = new Set<string>();
  private open: number;

  constructor(openRows: HeadlineRow[], private readonly settings: ContentSettings) {
    for (const row of openRows) {
      this.keys.set(row.textKey, row);
      this.slugs.add(row.slug);
    }
    this.open = openRows.length;
  }

  slugInUse(slug: string) {
    return this.slugs.has(slug) || this.batchSlugs.has(slug);
  }

  // Returns the refusal, or null when the headline may be stored.
  refusal(headline: string, slug: string): Omit<Skipped, 'index' | 'headline'> | null {
    const key = textKey(headline);
    if (!key) return { code: 'empty-headline', reason: 'Give the headline some words.' };
    const avoided = firstMention(headline, this.settings.avoid);
    if (avoided) return { code: 'avoided-topic', reason: 'The settings avoid "' + avoided + '".' };
    const competitor = firstMention(headline, this.settings.excludedCompetitors);
    if (competitor) return { code: 'excluded-competitor', reason: 'The settings exclude "' + competitor + '".' };
    if (this.batchKeys.has(key) || this.batchSlugs.has(slug)) {
      return { code: 'duplicate-in-request', reason: 'The same headline or slug appears earlier in this request.' };
    }
    const existing = this.keys.get(key);
    if (existing) {
      const sameWording = words(existing.headline) === words(headline);
      if (sameWording) return { code: 'duplicate-headline', reason: 'The queue already has "' + existing.headline + '".' };
      return { code: 'duplicate-year-variant', reason: 'The queue already has "' + existing.headline + '" for another year.' };
    }
    if (this.slugs.has(slug)) return { code: 'duplicate-slug', reason: 'Another open headline uses the slug ' + slug + '.' };
    if (this.open >= openHeadlineLimit) {
      return { code: 'limit-reached', reason: 'A project holds at most ' + openHeadlineLimit + ' open headlines.' };
    }
    return null;
  }

  accept(headline: string, slug: string) {
    this.batchKeys.add(textKey(headline));
    this.batchSlugs.add(slug);
    this.open += 1;
  }
}

@Injectable()
export class ContentPlanService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService) {}
  private get db() { return this.storage.db; }

  async settings(tenant: string, projectId: string): Promise<ContentSettings> {
    await this.research.project(tenant, projectId);
    const [row] = await this.db.select().from(contentSettings).where(eq(contentSettings.projectId, projectId));
    return row ?? defaults(projectId);
  }

  // Fields left out keep their value. Every real change raises the revision.
  async saveSettings(tenant: string, projectId: string, input: ContentSettingsDto) {
    await this.research.project(tenant, projectId);
    return this.db.transaction(async tx => {
      const locked = () => tx.select().from(contentSettings).where(eq(contentSettings.projectId, projectId)).for('update');
      let [current] = await locked();
      let firstSave = false;
      if (!current) {
        // Two first saves can race. The second one then updates the row the first one created.
        const [created] = await tx.insert(contentSettings).values({ projectId }).onConflictDoNothing().returning();
        firstSave = created !== undefined;
        [current] = await locked();
      }
      if (!current) throw new ConflictException('The settings changed while they were saved. Save them again.');
      const next = { ...current };
      for (const field of settingsFields) {
        if (input[field] !== undefined) Object.assign(next, { [field]: input[field] });
      }
      const changed = settingsFields.some(field => JSON.stringify(current[field]) !== JSON.stringify(next[field]));
      if (!changed) return current;
      const values = Object.fromEntries(settingsFields.map(field => [field, next[field]]));
      const readsChanged = current.linkRefreshDays !== next.linkRefreshDays;
      if (readsChanged) Object.assign(values, { linkRefreshDueAt: firstScheduledRead(next.linkRefreshDays) });
      const revision = firstSave ? current.revision : current.revision + 1;
      const [saved] = await tx.update(contentSettings).set({ ...values, revision, updatedAt: new Date() })
        .where(eq(contentSettings.projectId, projectId)).returning();
      return saved!;
    });
  }

  private async openRows(projectId: string) {
    return this.db.select().from(contentHeadlines)
      .where(and(eq(contentHeadlines.projectId, projectId), ne(contentHeadlines.state, 'declined')));
  }

  async gate(tenant: string, projectId: string) {
    const settings = await this.settings(tenant, projectId);
    return { settings, gate: new HeadlineGate(await this.openRows(projectId), settings) };
  }

  // Inserts what the gate let through. A row that lost a race with a concurrent insert comes back as a duplicate.
  async insert(projectId: string, items: { index: number; value: NewHeadline }[]) {
    const inserted: HeadlineRow[] = [];
    const raced: Skipped[] = [];
    for (const { index, value } of items) {
      // The database clock moves between rows, so headlines added together keep the order they were given in.
      const scheduledAt = value.state === 'scheduled' ? sql`clock_timestamp()` : null;
      const [row] = await this.db.insert(contentHeadlines).values({ projectId, ...value, textKey: textKey(value.headline),
        scheduledAt }).onConflictDoNothing().returning();
      if (row) inserted.push(row);
      else raced.push({ index, headline: value.headline, code: 'duplicate-headline',
        reason: 'Another request added the same headline or slug meanwhile.' });
    }
    return { inserted, raced };
  }

  // Headlines a person or an agent adds are their choice, so they go straight to the queue.
  async add(tenant: string, projectId: string, input: AddContentHeadlinesDto) {
    const { gate } = await this.gate(tenant, projectId);
    const skipped: Skipped[] = [];
    const accepted: { index: number; value: NewHeadline }[] = [];
    input.headlines.forEach((item, index) => {
      const checked = addedHeadline(item, gate);
      if ('value' in checked) accepted.push({ index, value: checked.value });
      else skipped.push({ index, ...checked });
    });
    const { inserted, raced } = await this.insert(projectId, accepted);
    const allSkipped = [...skipped, ...raced].sort((a, b) => a.index - b.index);
    return { inserted: inserted.map(headlineView), skipped: allSkipped,
      summary: { inserted: inserted.length, skipped: allSkipped.length } };
  }

  // A headline that reports on one story: the checks of any added headline, and each story planned once.
  async addSourced(tenant: string, projectId: string, item: Record<string, unknown>, source: HeadlineSource) {
    const { gate } = await this.gate(tenant, projectId);
    const checked = addedHeadline(item, gate);
    if (!('value' in checked)) {
      if (inputRefusals.has(checked.code)) throw new BadRequestException(checked.reason);
      throw new ConflictException(checked.reason);
    }
    const { inserted } = await this.insert(projectId, [{ index: 0, value: { ...checked.value, source } }]);
    const [row] = inserted;
    if (!row) throw new ConflictException('Another request planned this story or this headline meanwhile.');
    return headlineView(row);
  }

  // Every query a headline was ever planned for, declined ones included, so a suggestion never comes back.
  private async usedKeys(projectId: string) {
    const rows = await this.db.select({ textKey: contentHeadlines.textKey, keyword: contentHeadlines.keyword })
      .from(contentHeadlines).where(eq(contentHeadlines.projectId, projectId));
    const keys = new Set<string>();
    for (const row of rows) {
      keys.add(row.textKey);
      if (row.keyword) keys.add(textKey(row.keyword));
    }
    return keys;
  }

  // Turns completed keyword research into headlines, the best opportunity first.
  async suggest(tenant: string, projectId: string, input: SuggestContentHeadlinesDto) {
    const project = await this.research.project(tenant, projectId);
    const { settings, gate } = await this.gate(tenant, projectId);
    const sources = await this.db.select({ id: runs.id, observations: runs.observations }).from(runs)
      .where(and(eq(runs.projectId, projectId), eq(runs.status, 'completed'), inArray(runs.capability, keywordCapabilities)))
      .orderBy(desc(runs.completedAt), desc(runs.id)).limit(suggestionRunLimit);
    if (!sources.length) {
      throw new ConflictException('Run keyword research or a keyword gap first. Suggestions come from its results.');
    }
    const used = await this.usedKeys(projectId);
    const best = new Map<string, KeywordCandidate>();
    for (const run of sources) {
      for (const observation of run.observations) {
        const candidate = candidateFrom(run.id, observation);
        if (!candidate) continue;
        const key = textKey(candidate.evidence.keyword);
        if (!key || used.has(key)) continue;
        const kept = best.get(key);
        if (!kept || candidate.score > kept.score) best.set(key, candidate);
      }
    }
    const ranked = [...best.values()].sort((a, b) => b.score - a.score);
    const wanted = input.limit ?? defaultSuggestionCount;
    const language = settings.language ?? project.language;
    const state: HeadlineState = settings.autopilot ? 'scheduled' : 'suggested';
    const accepted: { index: number; value: NewHeadline }[] = [];
    let refused = 0;
    for (const { evidence } of ranked) {
      if (accepted.length >= wanted) break;
      const headline = suggestedHeadline(evidence.keyword, evidence.intent, language);
      const slug = freeSlug(gate, headline);
      const refusal = slug ? gate.refusal(headline, slug) : { code: 'duplicate-slug' };
      if (refusal?.code === 'limit-reached') break;
      if (refusal || !slug) {
        refused += 1;
        continue;
      }
      gate.accept(headline, slug);
      accepted.push({ index: accepted.length, value: { headline, slug, brief: null, keyword: evidence.keyword.slice(0, 200),
        origin: 'suggested', evidence, state } });
    }
    const { inserted, raced } = await this.insert(projectId, accepted);
    return { inserted: inserted.map(headlineView),
      summary: { inserted: inserted.length, available: ranked.length, refused: refused + raced.length, runs: sources.length } };
  }

  async list(tenant: string, projectId: string, page: Page, state?: string) {
    await this.research.project(tenant, projectId);
    if (state !== undefined && !(headlineStates as readonly string[]).includes(state)) {
      throw new BadRequestException('Unknown headline state.');
    }
    const rows = await this.db.select().from(contentHeadlines).where(and(eq(contentHeadlines.projectId, projectId),
      state ? eq(contentHeadlines.state, state as HeadlineState) : undefined))
      .orderBy(...listOrder(state)).limit(page.limit).offset(page.offset);
    return rows.map(headlineView);
  }

  // The order the writer will take: what it is writing, then prioritized headlines, then the oldest scheduled first.
  async queue(tenant: string, projectId: string, page: Page) {
    const settings = await this.settings(tenant, projectId);
    const writingFirst = sql`case when ${contentHeadlines.state} = 'writing' then 0 else 1 end`;
    const rows = await this.db.select({ headline: contentHeadlines, job: contentWritingJobs }).from(contentHeadlines)
      .leftJoin(contentWritingJobs, eq(contentWritingJobs.headlineId, contentHeadlines.id))
      .where(and(eq(contentHeadlines.projectId, projectId), inArray(contentHeadlines.state, ['writing', 'scheduled'])))
      .orderBy(writingFirst, desc(contentHeadlines.prioritized), asc(contentHeadlines.scheduledAt), asc(contentHeadlines.id))
      .limit(page.limit).offset(page.offset);
    const totals = await this.db.select({ state: contentHeadlines.state, total: count() }).from(contentHeadlines)
      .where(eq(contentHeadlines.projectId, projectId)).groupBy(contentHeadlines.state);
    const counts = Object.fromEntries(headlineStates.map(state => [state,
      Number(totals.find(row => row.state === state)?.total ?? 0)]));
    const [prioritized] = await this.db.select({ total: count() }).from(contentHeadlines).where(and(
      eq(contentHeadlines.projectId, projectId), eq(contentHeadlines.state, 'scheduled'), eq(contentHeadlines.prioritized, true)));
    return {
      pace: { count: settings.paceCount, period: settings.pacePeriod }, autopilot: settings.autopilot,
      counts: { ...counts, prioritized: Number(prioritized?.total ?? 0) },
      items: rows.map(({ headline, job }, index) => ({ position: page.offset + index + 1, ...headlineView(headline),
        writing: writingSummary(job) })),
    };
  }

  private async row(tenant: string, projectId: string, headlineId: string) {
    await this.research.project(tenant, projectId);
    const [row] = await this.db.select().from(contentHeadlines).where(and(eq(contentHeadlines.projectId, projectId),
      eq(contentHeadlines.id, headlineId)));
    if (!row) throw new NotFoundException('Headline was not found.');
    return row;
  }

  async read(tenant: string, projectId: string, headlineId: string) {
    return headlineView(await this.row(tenant, projectId, headlineId));
  }

  // Changes a headline only from the state it was read in, so two concurrent changes cannot both apply.
  private async save(row: HeadlineRow, values: Partial<HeadlineRow>) {
    try {
      const [saved] = await this.db.update(contentHeadlines).set({ ...values, updatedAt: new Date() })
        .where(and(eq(contentHeadlines.id, row.id), eq(contentHeadlines.state, row.state))).returning();
      if (!saved) throw new ConflictException('The headline changed meanwhile. Read it again.');
      return headlineView(saved);
    } catch (error) {
      if (!isUniqueViolation(error)) throw error;
      throw new ConflictException('Another open headline already uses this wording or slug.');
    }
  }

  async update(tenant: string, projectId: string, headlineId: string, input: ContentHeadlineUpdateDto) {
    const row = await this.row(tenant, projectId, headlineId);
    if (!editable.includes(row.state)) throw new ConflictException('Only a suggested or scheduled headline can change.');
    const headline = input.headline?.replace(/\s+/g, ' ') ?? row.headline;
    const slug = input.slug ?? row.slug;
    const wordingChanged = headline !== row.headline || slug !== row.slug;
    if (wordingChanged) {
      const settings = await this.settings(tenant, projectId);
      const others = (await this.openRows(projectId)).filter(other => other.id !== row.id);
      const refusal = new HeadlineGate(others, settings).refusal(headline, slug);
      if (refusal) throw new ConflictException(refusal.reason);
    }
    const brief = input.brief === undefined ? row.brief : (input.brief?.trim() || null);
    const prioritized = input.prioritized ?? row.prioritized;
    return this.save(row, { headline, slug, textKey: textKey(headline), brief, prioritized });
  }

  async schedule(tenant: string, projectId: string, headlineId: string) {
    const row = await this.row(tenant, projectId, headlineId);
    if (row.state === 'scheduled') return headlineView(row);
    if (row.state !== 'suggested' && row.state !== 'declined') {
      throw new ConflictException('A ' + row.state + ' headline cannot be scheduled again.');
    }
    const now = new Date();
    return this.save(row, { state: 'scheduled', scheduledAt: now, decidedAt: now });
  }

  async decline(tenant: string, projectId: string, headlineId: string) {
    const row = await this.row(tenant, projectId, headlineId);
    if (row.state === 'declined') return headlineView(row);
    if (!editable.includes(row.state)) throw new ConflictException('A ' + row.state + ' headline cannot be declined.');
    return this.save(row, { state: 'declined', prioritized: false, decidedAt: new Date() });
  }
}
