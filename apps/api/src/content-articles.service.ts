import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, desc, eq, inArray } from 'drizzle-orm';
import { toolDocument, type ArticleTool } from '@ever-pinler/providers';
import { articleChecks, articleHash, blockingChecks, wordCount, type ArticleDraft, type CheckContext } from './article-checks.js';
import { ContentPlanService, headlineView, type ContentSettings, type NewHeadline } from './content-plan.service.js';
import { textKey } from './content-rules.js';
import { ResearchDatabase } from './database.js';
import type { ApproveArticleDto, ArticleUpdateDto, SubmitArticleDraftDto } from './dto.js';
import type { Page } from './research.service.js';
import { ResearchService } from './research.service.js';
import { linkableDomain, siteLinks, suggestionsFor } from './site-links.js';
import { articleStates, contentArticles, contentArticleVersions, contentHeadlines, contentPageRows, contentToolJobs,
  type ArticleCheck, type ArticleCover, type ArticleOrigin, type HeadlineSourceKind, type HeadlineState } from './schema.js';

type ArticleRow = typeof contentArticles.$inferSelect;
type HeadlineRow = typeof contentHeadlines.$inferSelect;
type ToolJobRow = typeof contentToolJobs.$inferSelect;
type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];

const writable: HeadlineState[] = ['scheduled', 'writing'];
const isUniqueViolation = (error: unknown) => (error as { code?: string; cause?: { code?: string } })?.code === '23505'
  || (error as { cause?: { code?: string } })?.cause?.code === '23505';
const constraintOf = (error: unknown) => (error as { constraint?: string; cause?: { constraint?: string } })?.constraint
  ?? (error as { cause?: { constraint?: string } })?.cause?.constraint;
const metaDescriptionRange = { min: 70, max: 160 };
const shortArticleWords = 300;
const titleShownLength = 60;

export const articleKinds = ['article', 'news', 'video'] as const;
export type ArticleKind = (typeof articleKinds)[number];

// An article about a news story is news and one written from a video is video, so a site can show them apart from its
// evergreen articles.
export function articleKind(headline: Pick<HeadlineRow, 'source'>): ArticleKind {
  if (!headline.source) return 'article';
  return headline.source.kind;
}

function sourceUrl(headline: Pick<HeadlineRow, 'source'>, kind: HeadlineSourceKind) {
  if (headline.source?.kind !== kind) return null;
  return headline.source.url;
}

function checkContext(settings: ContentSettings, headline: Pick<HeadlineRow, 'keyword' | 'source'>,
  linkable: string | null): CheckContext {
  return { keyword: headline.keyword, avoid: settings.avoid, excludedCompetitors: settings.excludedCompetitors,
    linkableDomain: linkable, storyUrl: sourceUrl(headline, 'news'), videoUrl: sourceUrl(headline, 'video') };
}

type DraftFields = Pick<ArticleRow, 'title' | 'slug' | 'metaDescription' | 'markdown' | 'sources' | 'cover' | 'tool'>;

function draftOf(row: DraftFields): ArticleDraft {
  return { title: row.title, slug: row.slug, metaDescription: row.metaDescription, markdown: row.markdown,
    sources: row.sources, cover: row.cover, tool: row.tool };
}

// Lists name the tool. Its code comes with the article or the version read.
export function toolTitle(tool: ArticleTool | null) {
  if (!tool) return null;
  return tool.title;
}

// The exact page the published frame runs, so a preview shows what visitors get.
function toolPage(tool: ArticleTool | null) {
  if (!tool) return null;
  return toolDocument(tool.html);
}

// Where Pinler's writing of the article's mini-tool stands, so a failure stays visible on the article.
export function toolWritingView(row: ToolJobRow) {
  const { projectId: _, ...job } = row;
  return job;
}

// The checks a written tool fails, when they would hold the approval. Pinler keeps such a tool off the article.
export class ToolRefused extends Error {
  constructor(readonly checks: ArticleCheck[]) {
    super('The mini-tool the model wrote was not saved. ' + checks.map(check => check.message).join(' ') + ' Ask again.');
  }
}

const toolChangedMeanwhile = 'Someone changed the mini-tool while Pinler wrote one, so the article keeps theirs. Ask '
  + 'again to replace it.';

function toolKey(tool: ArticleTool | null) {
  if (!tool) return '';
  return JSON.stringify([tool.title, tool.html, tool.height]);
}

function checkKey(check: ArticleCheck) {
  return check.code + '\n' + check.message;
}

// The checks holding the approval after a change that were not there before it.
function addedBlockers(before: ArticleCheck[], after: ArticleCheck[]) {
  const known = new Set(blockingChecks(before).map(checkKey));
  return blockingChecks(after).filter(check => !known.has(checkKey(check)));
}

type StructuredFields = Pick<ArticleRow, 'title' | 'metaDescription' | 'language' | 'createdAt' | 'updatedAt'
  | 'markdown' | 'sources' | 'publishedAt' | 'cover'>;

// The licence fields let search engines show who to credit and where the licence is.
function imageObject(cover: ArticleCover) {
  const image: Record<string, unknown> = { '@type': 'ImageObject', url: cover.url, width: cover.width,
    height: cover.height, creditText: cover.credit, acquireLicensePage: cover.page };
  if (cover.licenseUrl) image.license = cover.licenseUrl;
  return image;
}

function schemaType(kind: ArticleKind) {
  if (kind === 'news') return 'NewsArticle';
  return 'BlogPosting';
}

// Structured data a page can embed as it is. The site adds the page URL.
export function jsonLd(row: StructuredFields, headline: Pick<HeadlineRow, 'keyword' | 'source'>, url: string | null = null) {
  const { keyword } = headline;
  const data: Record<string, unknown> = {
    '@context': 'https://schema.org',
    '@type': schemaType(articleKind(headline)),
    headline: row.title.slice(0, 110),
    description: row.metaDescription,
    inLanguage: row.language,
    dateCreated: row.createdAt.toISOString(),
    dateModified: row.updatedAt.toISOString(),
    wordCount: wordCount(row.markdown),
  };
  if (row.publishedAt) data.datePublished = row.publishedAt.toISOString();
  if (url) {
    data.url = url;
    data.mainEntityOfPage = url;
  }
  if (keyword) data.keywords = keyword;
  if (row.sources.length) data.citation = row.sources;
  if (row.cover) data.image = imageObject(row.cover);
  return data;
}

function summaryOf(row: ArticleRow) {
  const { markdown, tool, ...rest } = row;
  const blocking = blockingChecks(row.checks).length;
  return { ...rest, toolTitle: toolTitle(tool), wordCount: wordCount(markdown), blocking,
    warnings: row.checks.length - blocking };
}

function writingFor(language: string, audience: string) {
  if (!audience) return 'Write in ' + language + '.';
  return 'Write in ' + language + ' for ' + audience + '.';
}

// A page of a page set, ready to store with its headline.
export interface MadePage {
  rowId: string;
  headline: NewHeadline;
  draft: ArticleDraft;
}

interface PageContext {
  projectId: string;
  language: string;
  checks: ArticleCheck[];
}

function conflictFrom(error: unknown): never {
  if (!isUniqueViolation(error)) throw error;
  if (constraintOf(error) === 'content_articles_headline') {
    throw new ConflictException('This headline already has an article. Edit the article instead.');
  }
  throw new ConflictException('Another article already uses this slug.');
}

@Injectable()
export class ContentArticlesService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(ContentPlanService) private readonly plan: ContentPlanService) {}
  private get db() { return this.storage.db; }

  private async headline(projectId: string, headlineId: string) {
    const [row] = await this.db.select().from(contentHeadlines).where(and(eq(contentHeadlines.projectId, projectId),
      eq(contentHeadlines.id, headlineId)));
    if (!row) throw new NotFoundException('Headline was not found.');
    return row;
  }

  private async article(tenant: string, projectId: string, articleId: string) {
    await this.research.project(tenant, projectId);
    const [row] = await this.db.select().from(contentArticles).where(and(eq(contentArticles.projectId, projectId),
      eq(contentArticles.id, articleId)));
    if (!row) throw new NotFoundException('Article was not found.');
    return row;
  }

  private async view(row: ArticleRow) {
    const headline = await this.headline(row.projectId, row.headlineId);
    return { ...summaryOf(row), markdown: row.markdown, tool: row.tool, toolPage: toolPage(row.tool),
      toolWriting: await this.toolWriting(row.id), jsonLd: jsonLd(row, headline), headline: headlineView(headline) };
  }

  private async toolWriting(articleId: string) {
    const [job] = await this.db.select().from(contentToolJobs).where(eq(contentToolJobs.articleId, articleId));
    if (!job) return null;
    return toolWritingView(job);
  }

  // The site domain when the site has another page the article could link to.
  private async linkable(projectId: string, domain: string, slug: string) {
    const links = await siteLinks(this.db, projectId);
    return linkableDomain(links, { slug }, domain);
  }

  // What the checks of a stored article read: today's settings, its headline and the site's pages.
  private async contextOf(tenant: string, projectId: string, headlineId: string, slug: string) {
    const project = await this.research.project(tenant, projectId);
    const settings = await this.plan.settings(tenant, projectId);
    const headline = await this.headline(projectId, headlineId);
    const linkable = await this.linkable(projectId, project.domain, slug);
    return checkContext(settings, headline, linkable);
  }

  private async saveVersion(tx: Transaction, row: ArticleRow) {
    await tx.insert(contentArticleVersions).values({ articleId: row.id, revision: row.revision, ...draftOf(row),
      origin: row.origin, contentHash: row.contentHash });
  }

  // Everything a person or an agent needs to write the article Pinler will accept.
  async brief(tenant: string, projectId: string, headlineId: string) {
    const project = await this.research.project(tenant, projectId);
    const settings = await this.plan.settings(tenant, projectId);
    const headline = await this.headline(projectId, headlineId);
    const [article] = await this.db.select().from(contentArticles).where(eq(contentArticles.headlineId, headlineId));
    const language = settings.language ?? project.language;
    const instructions = [
      writingFor(language, settings.audience),
      'The title is the page heading. Use ## for sections and keep the title within ' + titleShownLength + ' characters.',
      'Write a meta description of ' + metaDescriptionRange.min + ' to ' + metaDescriptionRange.max + ' characters.',
      'Link the source of every figure in its paragraph, or list the sources.',
    ];
    if (headline.keyword) instructions.push('Use the query "' + headline.keyword + '" in the title or the opening.');
    if (settings.excludedCompetitors.length) {
      instructions.push('Never name ' + settings.excludedCompetitors.join(', ') + '.');
    }
    if (settings.avoid.length) instructions.push('Stay away from ' + settings.avoid.join(', ') + '.');
    const story = headline.source;
    if (story?.kind === 'news') {
      instructions.push('Report on the story at ' + story.url + ' with only the facts it gives, in your own words, and '
        + 'link it where the article first uses it.');
    }
    if (story?.kind === 'video') {
      instructions.push('Write from what the video at ' + story.url + ' says, with only the facts it gives, in your own '
        + 'words, and put its address alone on a line after the opening paragraph so the site shows the video.');
    }
    const links = await siteLinks(this.db, projectId);
    const topic = { keyword: headline.keyword, title: headline.headline, slug: article?.slug ?? headline.slug };
    const internalLinks = suggestionsFor(links, topic, project.domain).map(({ url, title }) => ({ url, title }));
    if (internalLinks.length) instructions.push('Link to the pages in internalLinks where they help the reader.');
    return {
      headline: headlineView(headline), project: { name: project.name, domain: project.domain, market: project.market },
      language, audience: settings.audience, cover: settings.cover, avoid: settings.avoid,
      excludedCompetitors: settings.excludedCompetitors,
      rules: { titleShownLength, metaDescription: metaDescriptionRange, shortArticleWords },
      instructions, internalLinks,
      article: article ? { id: article.id, revision: article.revision, state: article.state,
        contentHash: article.contentHash } : null,
    };
  }

  // Stores the first version of a headline's article and marks the headline written.
  async submit(tenant: string, projectId: string, headlineId: string, input: SubmitArticleDraftDto,
    writtenBy?: ArticleOrigin) {
    const project = await this.research.project(tenant, projectId);
    const settings = await this.plan.settings(tenant, projectId);
    const headline = await this.headline(projectId, headlineId);
    if (!writable.includes(headline.state)) {
      throw new ConflictException('Only a scheduled headline can get an article. This one is ' + headline.state + '.');
    }
    const draft: ArticleDraft = { title: input.title ?? headline.headline, slug: input.slug ?? headline.slug,
      metaDescription: input.metaDescription, markdown: input.markdown, sources: input.sources ?? [] };
    const origin: ArticleOrigin = writtenBy ?? input.origin ?? 'manual';
    const linkable = await this.linkable(projectId, project.domain, draft.slug);
    const checks = articleChecks(draft, checkContext(settings, headline, linkable));
    try {
      const saved = await this.db.transaction(async tx => {
        const [row] = await tx.insert(contentArticles).values({ projectId, headlineId, ...draft, origin, checks,
          language: settings.language ?? project.language, contentHash: articleHash(draft) }).returning();
        await this.saveVersion(tx, row!);
        const [written] = await tx.update(contentHeadlines).set({ state: 'written', updatedAt: new Date() })
          .where(and(eq(contentHeadlines.id, headlineId), inArray(contentHeadlines.state, writable))).returning();
        if (!written) throw new ConflictException('The headline changed meanwhile. Read it again.');
        return row!;
      });
      return this.view(saved);
    } catch (error) {
      conflictFrom(error);
    }
  }

  // The checks a page would get, so a preview shows them before anything is stored.
  async pageChecks(tenant: string, projectId: string, draft: ArticleDraft) {
    const project = await this.research.project(tenant, projectId);
    const settings = await this.plan.settings(tenant, projectId);
    const linkable = await this.linkable(projectId, project.domain, draft.slug);
    return articleChecks(draft, checkContext(settings, { keyword: null, source: null }, linkable));
  }

  // Each page's headline is stored as written together with its article, so the writing queue and the writer never
  // see it. A page whose headline or slug another request took meanwhile comes back as null.
  async makePages(tenant: string, projectId: string, pages: MadePage[]) {
    const project = await this.research.project(tenant, projectId);
    const settings = await this.plan.settings(tenant, projectId);
    const links = await siteLinks(this.db, projectId);
    const language = settings.language ?? project.language;
    const made: (ReturnType<typeof summaryOf> | null)[] = [];
    for (const page of pages) {
      const linkable = linkableDomain(links, { slug: page.draft.slug }, project.domain);
      const checks = articleChecks(page.draft, checkContext(settings, { keyword: null, source: null }, linkable));
      made.push(await this.insertPage(page, { projectId, language, checks }));
    }
    return made;
  }

  private async insertPage(page: MadePage, context: PageContext) {
    const { projectId } = context;
    try {
      return await this.db.transaction(async tx => {
        const [headline] = await tx.insert(contentHeadlines).values({ projectId, ...page.headline, state: 'written',
          textKey: textKey(page.headline.headline) }).onConflictDoNothing().returning();
        if (!headline) return null;
        const [row] = await tx.insert(contentArticles).values({ projectId, headlineId: headline.id, ...page.draft,
          origin: 'template', checks: context.checks, language: context.language,
          contentHash: articleHash(page.draft) }).returning();
        await this.saveVersion(tx, row!);
        await tx.update(contentPageRows).set({ articleId: row!.id }).where(eq(contentPageRows.id, page.rowId));
        return summaryOf(row!);
      });
    } catch (error) {
      if (isUniqueViolation(error)) return null;
      throw error;
    }
  }

  async list(tenant: string, projectId: string, page: Page, state?: string) {
    await this.research.project(tenant, projectId);
    if (state !== undefined && !(articleStates as readonly string[]).includes(state)) {
      throw new BadRequestException('Unknown article state.');
    }
    const rows = await this.db.select().from(contentArticles).where(and(eq(contentArticles.projectId, projectId),
      state ? eq(contentArticles.state, state as ArticleRow['state']) : undefined))
      .orderBy(desc(contentArticles.updatedAt), desc(contentArticles.id)).limit(page.limit).offset(page.offset);
    return rows.map(summaryOf);
  }

  async read(tenant: string, projectId: string, articleId: string) {
    return this.view(await this.article(tenant, projectId, articleId));
  }

  async update(tenant: string, projectId: string, articleId: string, input: ArticleUpdateDto) {
    const row = await this.current(tenant, projectId, articleId, input.revision);
    const draft: ArticleDraft = { title: input.title ?? row.title, slug: input.slug ?? row.slug,
      metaDescription: input.metaDescription ?? row.metaDescription, markdown: input.markdown ?? row.markdown,
      sources: input.sources ?? row.sources, cover: row.cover, tool: row.tool };
    return this.saveDraft(tenant, projectId, row, draft, input.origin ?? 'manual');
  }

  // A new cover, or none, is a new version like any other change.
  async changeCover(tenant: string, projectId: string, articleId: string, revision: number, cover: ArticleCover | null,
    origin: ArticleOrigin) {
    const row = await this.current(tenant, projectId, articleId, revision);
    return this.saveDraft(tenant, projectId, row, { ...draftOf(row), cover }, origin);
  }

  // A new mini-tool, or none, is a new version like any other change.
  async changeTool(tenant: string, projectId: string, articleId: string, revision: number, tool: ArticleTool | null,
    origin: ArticleOrigin) {
    const row = await this.current(tenant, projectId, articleId, revision);
    return this.saveDraft(tenant, projectId, row, { ...draftOf(row), tool }, origin);
  }

  // Pinler's writer saves its tool as a new version of the article as it stands now, unless someone set or removed a
  // tool since it was asked. A tool whose own checks would hold the approval is never saved.
  async saveWrittenTool(tenant: string, projectId: string, articleId: string, askedRevision: number, tool: ArticleTool) {
    const row = await this.article(tenant, projectId, articleId);
    const [asked] = await this.db.select({ tool: contentArticleVersions.tool }).from(contentArticleVersions)
      .where(and(eq(contentArticleVersions.articleId, articleId), eq(contentArticleVersions.revision, askedRevision)));
    const askedTool = asked?.tool ?? null;
    if (toolKey(askedTool) !== toolKey(row.tool)) throw new ConflictException(toolChangedMeanwhile);
    const draft: ArticleDraft = { ...draftOf(row), tool };
    const context = await this.contextOf(tenant, projectId, row.headlineId, row.slug);
    const before = articleChecks({ ...draftOf(row), tool: null }, context);
    const added = addedBlockers(before, articleChecks(draft, context));
    if (added.length) throw new ToolRefused(added);
    return this.saveDraft(tenant, projectId, row, draft, 'pinler');
  }

  // The article as the revision read left it, or a conflict when someone changed it since.
  private async current(tenant: string, projectId: string, articleId: string, revision: number) {
    const row = await this.article(tenant, projectId, articleId);
    if (revision !== row.revision) {
      throw new ConflictException('The article changed since revision ' + revision + '. Read it again.');
    }
    return row;
  }

  // Each real change is a new version and needs a new approval.
  private async saveDraft(tenant: string, projectId: string, row: ArticleRow, draft: ArticleDraft,
    origin: ArticleOrigin) {
    const contentHash = articleHash(draft);
    if (contentHash === row.contentHash) return this.view(row);
    const checks = articleChecks(draft, await this.contextOf(tenant, projectId, row.headlineId, draft.slug));
    try {
      const saved = await this.db.transaction(async tx => {
        const [next] = await tx.update(contentArticles).set({ ...draft, checks, contentHash, state: 'draft',
          origin, revision: row.revision + 1, approvedHash: null, approvedAt: null,
          updatedAt: new Date() })
          .where(and(eq(contentArticles.id, row.id), eq(contentArticles.revision, row.revision))).returning();
        if (!next) throw new ConflictException('The article changed meanwhile. Read it again.');
        await this.saveVersion(tx, next);
        return next;
      });
      return this.view(saved);
    } catch (error) {
      conflictFrom(error);
    }
  }

  async versions(tenant: string, projectId: string, articleId: string, page: Page) {
    await this.article(tenant, projectId, articleId);
    const rows = await this.db.select().from(contentArticleVersions).where(eq(contentArticleVersions.articleId, articleId))
      .orderBy(desc(contentArticleVersions.revision)).limit(page.limit).offset(page.offset);
    return rows.map(({ markdown, tool, ...version }) => ({ ...version, toolTitle: toolTitle(tool),
      wordCount: wordCount(markdown) }));
  }

  async version(tenant: string, projectId: string, articleId: string, revision: number) {
    await this.article(tenant, projectId, articleId);
    const [row] = await this.db.select().from(contentArticleVersions).where(and(
      eq(contentArticleVersions.articleId, articleId), eq(contentArticleVersions.revision, revision)));
    if (!row) throw new NotFoundException('Version was not found.');
    return { ...row, wordCount: wordCount(row.markdown) };
  }

  // Approves exactly the content that was read. Checks run again against today's settings first.
  async approve(tenant: string, projectId: string, articleId: string, input: ApproveArticleDto) {
    const row = await this.article(tenant, projectId, articleId);
    const alreadyApproved = row.state === 'approved' && row.approvedHash === input.contentHash;
    if (alreadyApproved) return this.view(row);
    if (input.contentHash !== row.contentHash) {
      throw new ConflictException('The article changed since you read it. Read it again and approve what you read.');
    }
    const checks = articleChecks(draftOf(row), await this.contextOf(tenant, projectId, row.headlineId, row.slug));
    const blocking = blockingChecks(checks);
    const approved = blocking.length === 0;
    const now = new Date();
    const values: Partial<ArticleRow> = { checks, updatedAt: now };
    if (approved) Object.assign(values, { state: 'approved', approvedHash: row.contentHash, approvedAt: now });
    const [saved] = await this.db.update(contentArticles).set(values)
      .where(and(eq(contentArticles.id, row.id), eq(contentArticles.contentHash, row.contentHash))).returning();
    if (!saved) throw new ConflictException('The article changed meanwhile. Read it again.');
    if (!approved) {
      throw new ConflictException('Fix these first: ' + blocking.map(check => check.message).join(' '));
    }
    return this.view(saved);
  }
}
