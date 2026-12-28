import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, asc, count, desc, eq, type SQL } from 'drizzle-orm';
import { ResearchDatabase } from './database.js';
import type { ApprovePressReleaseDto, CreatePressReleaseDto, UpdatePressReleaseDto } from './dto.js';
import { blockingPressReleaseChecks, pressQuotes, pressReleaseChecks, pressReleaseHash, pressReleaseHtml, pressReleaseLimits,
  pressReleaseMarkdown, pressReleaseStates, pressReleaseText, type PressReleaseContent, type PressReleaseFormat,
  type PressReleaseState } from './press-releases.js';
import { ProductProfilesService } from './product-profiles.service.js';
import type { Page } from './research.service.js';
import { outreachSettings, pressReleases } from './schema.js';

type ReleaseRow = typeof pressReleases.$inferSelect;

const stale = 'The release changed while it was saved. Read it again.';
const archived = 'This release is archived. Restore it before changing it.';
const writers: Record<PressReleaseFormat, (content: PressReleaseContent) => string> = { markdown: pressReleaseMarkdown,
  html: pressReleaseHtml, text: pressReleaseText };

function contentOf(row: ReleaseRow): PressReleaseContent {
  return { kind: row.kind, headline: row.headline, subheading: row.subheading, city: row.city, releaseDate: row.releaseDate,
    body: row.body, quotes: row.quotes, evidence: row.evidence, about: row.about, contactName: row.contactName,
    contactEmail: row.contactEmail };
}

function releaseView(row: ReleaseRow) {
  const content = contentOf(row);
  const approved = row.approvedHash !== null && row.approvedHash === row.contentHash;
  return { id: row.id, state: row.state, ...content, checks: pressReleaseChecks(content), contentHash: row.contentHash, approved,
    approvedAt: row.approvedAt?.toISOString() ?? null, revision: row.revision, createdAt: row.createdAt.toISOString(),
    updatedAt: row.updatedAt.toISOString() };
}

function kept<T>(value: T | undefined, current: T) {
  if (value === undefined) return current;
  return value;
}

function quotesFrom(input: Record<string, unknown>[] | undefined, current: PressReleaseContent['quotes']) {
  if (input === undefined) return current;
  const read = pressQuotes(input);
  if (read.problem !== null) throw new BadRequestException(read.problem);
  return read.quotes;
}

@Injectable()
export class PressReleasesService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ProductProfilesService) private readonly profiles: ProductProfilesService) {}
  private get db() { return this.storage.db; }

  async list(tenant: string, projectId: string, state: PressReleaseState | null, page: Page) {
    await this.profiles.find(tenant, projectId);
    const scope: SQL[] = [eq(pressReleases.projectId, projectId)];
    const shown = [...scope];
    if (state) shown.push(eq(pressReleases.state, state));
    const rows = await this.db.select().from(pressReleases).where(and(...shown))
      .orderBy(desc(pressReleases.updatedAt), asc(pressReleases.id)).limit(page.limit).offset(page.offset);
    const tallies = await this.db.select({ state: pressReleases.state, total: count() }).from(pressReleases)
      .where(and(...scope)).groupBy(pressReleases.state);
    const counts = Object.fromEntries(pressReleaseStates.map(item => [item, 0])) as Record<PressReleaseState, number>;
    for (const tally of tallies) counts[tally.state] = tally.total;
    let total = Object.values(counts).reduce((sum, value) => sum + value, 0);
    if (state) total = counts[state];
    return { releases: rows.map(releaseView), total, counts, limit: page.limit, offset: page.offset };
  }

  async read(tenant: string, projectId: string, id: string) {
    return releaseView(await this.release(tenant, projectId, id));
  }

  // The closing paragraph and the contact start from what the project already says about itself.
  async create(tenant: string, projectId: string, input: CreatePressReleaseDto) {
    const profile = await this.profiles.find(tenant, projectId);
    const [existing] = await this.db.select({ total: count() }).from(pressReleases).where(eq(pressReleases.projectId, projectId));
    const full = (existing?.total ?? 0) >= pressReleaseLimits.perProject;
    if (full) {
      throw new ConflictException('A project keeps at most ' + pressReleaseLimits.perProject + ' releases. Reuse an older one.');
    }
    const [settings] = await this.db.select({ sender: outreachSettings.sender }).from(outreachSettings)
      .where(eq(outreachSettings.projectId, projectId));
    const about = (profile?.description ?? profile?.summary ?? '').slice(0, pressReleaseLimits.about);
    const content: PressReleaseContent = { kind: input.kind, headline: input.headline ?? '', subheading: null, city: '',
      releaseDate: null, body: '', quotes: [], evidence: [], about, contactName: settings?.sender?.name ?? '', contactEmail: null };
    const [row] = await this.db.insert(pressReleases).values({ projectId, ...content, contentHash: pressReleaseHash(content) })
      .returning();
    return releaseView(row!);
  }

  // Saves a new version. A change to the release drops its approval.
  async update(tenant: string, projectId: string, id: string, input: UpdatePressReleaseDto) {
    const row = await this.release(tenant, projectId, id);
    if (row.state === 'archived') throw new ConflictException(archived);
    if (input.revision !== row.revision) {
      throw new ConflictException('The release changed since revision ' + input.revision + '. Read it again.');
    }
    const current = contentOf(row);
    const next: PressReleaseContent = { kind: kept(input.kind, current.kind), headline: kept(input.headline, current.headline),
      subheading: kept(input.subheading, current.subheading), city: kept(input.city, current.city),
      releaseDate: kept(input.releaseDate, current.releaseDate), body: kept(input.body, current.body),
      quotes: quotesFrom(input.quotes, current.quotes), evidence: kept(input.evidence, current.evidence),
      about: kept(input.about, current.about), contactName: kept(input.contactName, current.contactName),
      contactEmail: kept(input.contactEmail, current.contactEmail) };
    const contentHash = pressReleaseHash(next);
    if (contentHash === row.contentHash) return releaseView(row);
    return this.save(row, { ...next, contentHash, state: 'draft', approvedHash: null, approvedAt: null });
  }

  // Approves exactly the version that was read.
  async approve(tenant: string, projectId: string, id: string, input: ApprovePressReleaseDto) {
    const row = await this.release(tenant, projectId, id);
    if (row.state === 'archived') throw new ConflictException(archived);
    if (input.contentHash !== row.contentHash) {
      throw new ConflictException('The release changed since you read it. Read it again, then approve it.');
    }
    if (row.state === 'approved') return releaseView(row);
    const [problem] = blockingPressReleaseChecks(pressReleaseChecks(contentOf(row)));
    if (problem) throw new BadRequestException(problem.message);
    return this.save(row, { state: 'approved', approvedHash: row.contentHash, approvedAt: new Date() });
  }

  async archive(tenant: string, projectId: string, id: string) {
    const row = await this.release(tenant, projectId, id);
    if (row.state === 'archived') return releaseView(row);
    return this.save(row, { state: 'archived' });
  }

  // An archived release comes back as it was: approved when its text still is the approved one.
  async restore(tenant: string, projectId: string, id: string) {
    const row = await this.release(tenant, projectId, id);
    if (row.state !== 'archived') return releaseView(row);
    const approved = row.approvedHash !== null && row.approvedHash === row.contentHash;
    let state: PressReleaseState = 'draft';
    if (approved) state = 'approved';
    return this.save(row, { state });
  }

  async export(tenant: string, projectId: string, id: string, format: PressReleaseFormat) {
    const row = await this.release(tenant, projectId, id);
    const approved = row.approvedHash !== null && row.approvedHash === row.contentHash;
    return { format, approved, contentHash: row.contentHash, content: writers[format](contentOf(row)) };
  }

  private async release(tenant: string, projectId: string, id: string) {
    await this.profiles.find(tenant, projectId);
    const [row] = await this.db.select().from(pressReleases)
      .where(and(eq(pressReleases.id, id), eq(pressReleases.projectId, projectId)));
    if (!row) throw new NotFoundException('This release does not exist in the project.');
    return row;
  }

  private async save(row: ReleaseRow, values: Partial<ReleaseRow>) {
    const [saved] = await this.db.update(pressReleases).set({ ...values, revision: row.revision + 1, updatedAt: new Date() })
      .where(and(eq(pressReleases.id, row.id), eq(pressReleases.revision, row.revision))).returning();
    if (!saved) throw new ConflictException(stale);
    return releaseView(saved);
  }
}
