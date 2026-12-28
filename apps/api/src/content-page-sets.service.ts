import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, asc, count, desc, eq, inArray, isNull, max } from 'drizzle-orm';
import type { ArticleDraft } from './article-checks.js';
import { ContentArticlesService, type MadePage } from './content-articles.service.js';
import { addedHeadline, ContentPlanService, type HeadlineGate } from './content-plan.service.js';
import { ResearchDatabase } from './database.js';
import type { MakePagesDto, PagePreviewDto, PageRowsDto, PageSetDto, PageSetUpdateDto } from './dto.js';
import {
  pageFieldNamePattern, pageFieldTypes, pageRowsPerRequest, parseTemplate, renderTemplate, rowValues, TemplateError,
  type PageField, type PageFieldType, type PageValues, type ParsedTemplate,
} from './page-template.js';
import { ResearchService, type Page } from './research.service.js';
import { contentPageRows, contentPageSets } from './schema.js';

type SetRow = typeof contentPageSets.$inferSelect;
type PageRow = typeof contentPageRows.$inferSelect;
type SetTemplates = Pick<SetRow, 'fields' | 'headlineTemplate' | 'metaTemplate' | 'bodyTemplate'>;

const setLimit = 50;
const rowLimit = 1000;
const labelLength = 80;
const fieldKeys = new Set(['name', 'label', 'type', 'required']);
const takenMeanwhile = 'Another request took this headline or slug meanwhile.';

interface Templates {
  headline: ParsedTemplate;
  meta: ParsedTemplate;
  body: ParsedTemplate;
}

export interface RenderedPage {
  headline: string;
  metaDescription: string;
  markdown: string;
}

interface SkippedRow {
  rowId: string;
  reason: string;
}

function isUniqueViolation(error: unknown) {
  const failure = error as { code?: string; cause?: { code?: string } } | null;
  return failure?.code === '23505' || failure?.cause?.code === '23505';
}

function trimmedText(value: unknown) {
  if (typeof value !== 'string') return '';
  return value.trim();
}

function fieldFrom(item: Record<string, unknown>, position: number): PageField {
  const where = 'Field ' + position + ': ';
  const unknown = Object.keys(item).find(key => !fieldKeys.has(key));
  if (unknown) throw new BadRequestException(where + 'a field takes name, label, type and required, not "' + unknown + '".');
  const name = trimmedText(item.name);
  if (!pageFieldNamePattern.test(name)) {
    throw new BadRequestException(where + 'use a name of lowercase letters, digits and underscores that starts with a '
      + 'letter, such as city.');
  }
  let label = trimmedText(item.label);
  if (!label) label = name;
  if (label.length > labelLength) throw new BadRequestException(where + 'keep the label within ' + labelLength + ' characters.');
  const type = item.type ?? 'text';
  const knownType = (pageFieldTypes as readonly unknown[]).includes(type);
  if (!knownType) throw new BadRequestException(where + 'the type is text, number, url or list.');
  const required = item.required ?? false;
  if (typeof required !== 'boolean') throw new BadRequestException(where + 'required is true or false.');
  return { name, label, type: type as PageFieldType, required };
}

function fieldsFrom(items: Record<string, unknown>[]) {
  const fields = items.map((item, index) => fieldFrom(item, index + 1));
  const names = new Set<string>();
  fields.forEach((field, index) => {
    if (names.has(field.name)) throw new BadRequestException('Field ' + (index + 1) + ': "' + field.name + '" is used twice.');
    names.add(field.name);
  });
  return fields;
}

// A set never stores a template it cannot render, so making pages later can only fail on a row's values.
function templatesOf(set: SetTemplates): Templates {
  try {
    return {
      headline: parseTemplate(set.headlineTemplate, set.fields, 'The headline template'),
      meta: parseTemplate(set.metaTemplate, set.fields, 'The meta description template'),
      body: parseTemplate(set.bodyTemplate, set.fields, 'The page template'),
    };
  } catch (error) {
    if (error instanceof TemplateError) throw new BadRequestException(error.message);
    throw error;
  }
}

function oneLine(text: string) {
  return text.replace(/\s+/g, ' ').trim();
}

function render(templates: Templates, values: PageValues): RenderedPage {
  return {
    headline: oneLine(renderTemplate(templates.headline, values)),
    metaDescription: oneLine(renderTemplate(templates.meta, values)),
    markdown: renderTemplate(templates.body, values).trim(),
  };
}

function setView(row: SetRow, rows: number, made: number) {
  const { projectId: _, ...set } = row;
  return { ...set, rows, made };
}

function rowView(row: PageRow) {
  const { setId: _, ...view } = row;
  return view;
}

function draftOf(page: RenderedPage, slug: string): ArticleDraft {
  return { title: page.headline, slug, metaDescription: page.metaDescription, markdown: page.markdown, sources: [] };
}

@Injectable()
export class ContentPageSetsService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(ContentPlanService) private readonly plan: ContentPlanService,
    @Inject(ContentArticlesService) private readonly articles: ContentArticlesService) {}
  private get db() { return this.storage.db; }

  private async set(tenant: string, projectId: string, setId: string) {
    await this.research.project(tenant, projectId);
    const [row] = await this.db.select().from(contentPageSets).where(and(eq(contentPageSets.projectId, projectId),
      eq(contentPageSets.id, setId)));
    if (!row) throw new NotFoundException('Page set was not found.');
    return row;
  }

  private async counts(setIds: string[]) {
    const counted = new Map<string, { rows: number; made: number }>();
    if (!setIds.length) return counted;
    const rows = await this.db.select({ setId: contentPageRows.setId, rows: count(), made: count(contentPageRows.articleId) })
      .from(contentPageRows).where(inArray(contentPageRows.setId, setIds)).groupBy(contentPageRows.setId);
    for (const row of rows) counted.set(row.setId, { rows: row.rows, made: row.made });
    return counted;
  }

  private async view(row: SetRow) {
    const counted = (await this.counts([row.id])).get(row.id);
    return setView(row, counted?.rows ?? 0, counted?.made ?? 0);
  }

  async list(tenant: string, projectId: string) {
    await this.research.project(tenant, projectId);
    const rows = await this.db.select().from(contentPageSets).where(eq(contentPageSets.projectId, projectId))
      .orderBy(desc(contentPageSets.createdAt), desc(contentPageSets.id));
    const counted = await this.counts(rows.map(row => row.id));
    return rows.map(row => setView(row, counted.get(row.id)?.rows ?? 0, counted.get(row.id)?.made ?? 0));
  }

  async read(tenant: string, projectId: string, setId: string) {
    return this.view(await this.set(tenant, projectId, setId));
  }

  async create(tenant: string, projectId: string, input: PageSetDto) {
    await this.research.project(tenant, projectId);
    const fields = fieldsFrom(input.fields);
    const set = { name: input.name, fields, headlineTemplate: input.headlineTemplate, metaTemplate: input.metaTemplate ?? '',
      bodyTemplate: input.bodyTemplate };
    templatesOf(set);
    const [held] = await this.db.select({ sets: count() }).from(contentPageSets)
      .where(eq(contentPageSets.projectId, projectId));
    if ((held?.sets ?? 0) >= setLimit) throw new ConflictException('A project holds at most ' + setLimit + ' page sets.');
    const [row] = await this.db.insert(contentPageSets).values({ projectId, ...set }).onConflictDoNothing().returning();
    if (!row) throw new ConflictException('Another page set is already called "' + input.name + '".');
    return setView(row, 0, 0);
  }

  async update(tenant: string, projectId: string, setId: string, input: PageSetUpdateDto) {
    const current = await this.set(tenant, projectId, setId);
    let fields = current.fields;
    if (input.fields) fields = fieldsFrom(input.fields);
    const changed = { name: input.name ?? current.name, fields,
      headlineTemplate: input.headlineTemplate ?? current.headlineTemplate,
      metaTemplate: input.metaTemplate ?? current.metaTemplate, bodyTemplate: input.bodyTemplate ?? current.bodyTemplate };
    templatesOf(changed);
    try {
      const [row] = await this.db.update(contentPageSets).set({ ...changed, updatedAt: new Date() })
        .where(eq(contentPageSets.id, setId)).returning();
      return this.view(row!);
    } catch (error) {
      if (!isUniqueViolation(error)) throw error;
      throw new ConflictException('Another page set is already called "' + changed.name + '".');
    }
  }

  // The articles a set made stay: they are ordinary articles once made.
  async remove(tenant: string, projectId: string, setId: string) {
    const row = await this.set(tenant, projectId, setId);
    const view = await this.view(row);
    await this.db.delete(contentPageSets).where(eq(contentPageSets.id, setId));
    return view;
  }

  async rows(tenant: string, projectId: string, setId: string, page: Page) {
    await this.set(tenant, projectId, setId);
    const rows = await this.db.select().from(contentPageRows).where(eq(contentPageRows.setId, setId))
      .orderBy(asc(contentPageRows.position), asc(contentPageRows.id)).limit(page.limit).offset(page.offset);
    return rows.map(rowView);
  }

  // Each row is checked against the fields. Rows past the set's limit are refused, the others are kept.
  async addRows(tenant: string, projectId: string, setId: string, input: PageRowsDto) {
    const set = await this.set(tenant, projectId, setId);
    const [stored] = await this.db.select({ rows: count(), last: max(contentPageRows.position) })
      .from(contentPageRows).where(eq(contentPageRows.setId, setId));
    const held = stored?.rows ?? 0;
    const skipped: { index: number; reason: string }[] = [];
    const accepted: { setId: string; position: number; values: PageValues }[] = [];
    let position = (stored?.last ?? 0) + 1;
    input.rows.forEach((item, index) => {
      const checked = rowValues(item, set.fields);
      if ('reason' in checked) {
        skipped.push({ index, reason: checked.reason });
        return;
      }
      if (held + accepted.length >= rowLimit) {
        skipped.push({ index, reason: 'A page set holds at most ' + rowLimit + ' rows.' });
        return;
      }
      accepted.push({ setId, position, values: checked.values });
      position += 1;
    });
    let inserted: PageRow[] = [];
    if (accepted.length) inserted = await this.db.insert(contentPageRows).values(accepted).returning();
    return { inserted: inserted.map(rowView), skipped,
      summary: { inserted: inserted.length, skipped: skipped.length } };
  }

  // The row goes, and the article made from it stays.
  async removeRow(tenant: string, projectId: string, setId: string, rowId: string) {
    await this.set(tenant, projectId, setId);
    const [row] = await this.db.delete(contentPageRows).where(and(eq(contentPageRows.setId, setId),
      eq(contentPageRows.id, rowId))).returning();
    if (!row) throw new NotFoundException('Row was not found.');
    return rowView(row);
  }

  // One page rendered from the given values, with the checks it would get. Nothing is stored.
  async preview(tenant: string, projectId: string, setId: string, input: PagePreviewDto) {
    const set = await this.set(tenant, projectId, setId);
    const checked = rowValues(input.values, set.fields);
    if ('reason' in checked) throw new BadRequestException(checked.reason);
    const page = render(templatesOf(set), checked.values);
    const { gate } = await this.plan.gate(tenant, projectId);
    const headline = addedHeadline({ headline: page.headline }, gate);
    if (!('value' in headline)) return { ...page, slug: null, refusal: headline.reason, checks: [] };
    const checks = await this.articles.pageChecks(tenant, projectId, draftOf(page, headline.value.slug));
    return { ...page, slug: headline.value.slug, refusal: null, checks };
  }

  private async rowsToMake(setId: string, ids: string[] | undefined) {
    const open = and(eq(contentPageRows.setId, setId), isNull(contentPageRows.articleId));
    let chosen = open;
    if (ids) chosen = and(open, inArray(contentPageRows.id, ids));
    return this.db.select().from(contentPageRows).where(chosen)
      .orderBy(asc(contentPageRows.position), asc(contentPageRows.id)).limit(pageRowsPerRequest);
  }

  private pageFrom(row: PageRow, set: SetRow, templates: Templates, gate: HeadlineGate): MadePage | SkippedRow {
    const checked = rowValues(row.values, set.fields);
    if ('reason' in checked) return { rowId: row.id, reason: checked.reason };
    const page = render(templates, checked.values);
    if (!page.markdown) return { rowId: row.id, reason: 'The page template gives this row an empty page.' };
    const headline = addedHeadline({ headline: page.headline }, gate);
    if (!('value' in headline)) return { rowId: row.id, reason: headline.reason };
    return { rowId: row.id, headline: headline.value, draft: draftOf(page, headline.value.slug) };
  }

  // Makes the article of each row that has none yet, oldest row first. Made articles wait for approval as usual.
  async make(tenant: string, projectId: string, setId: string, input: MakePagesDto) {
    const set = await this.set(tenant, projectId, setId);
    const templates = templatesOf(set);
    const { gate } = await this.plan.gate(tenant, projectId);
    const pages: MadePage[] = [];
    const skipped: SkippedRow[] = [];
    for (const row of await this.rowsToMake(setId, input.rows)) {
      const page = this.pageFrom(row, set, templates, gate);
      if ('reason' in page) skipped.push(page);
      else pages.push(page);
    }
    const results = await this.articles.makePages(tenant, projectId, pages);
    const made: { rowId: string; article: NonNullable<(typeof results)[number]> }[] = [];
    results.forEach((article, index) => {
      const { rowId } = pages[index]!;
      if (article) made.push({ rowId, article });
      else skipped.push({ rowId, reason: takenMeanwhile });
    });
    const [open] = await this.db.select({ rows: count() }).from(contentPageRows)
      .where(and(eq(contentPageRows.setId, setId), isNull(contentPageRows.articleId)));
    return { made, skipped, summary: { made: made.length, skipped: skipped.length, remaining: open?.rows ?? 0 } };
  }
}
