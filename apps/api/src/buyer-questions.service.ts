import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, desc, eq, inArray, sql } from 'drizzle-orm';
import { buyerQuestionLimits, competitorHost, pageFindings, suggestQuestions, uniqueCompetitors, uniqueQuestions,
  type KeywordIdea, type PageFindings, type ProductTerms } from './buyer-questions.js';
import { classifiedAnswers } from './citation-dataset.js';
import { candidateFrom, keywordCapabilities } from './content-plan.service.js';
import { textKey } from './content-rules.js';
import { ResearchDatabase } from './database.js';
import type { BuyerQuestionsDto, SuggestBuyerQuestionsDto, TrackBuyerQuestionsDto } from './dto.js';
import { ListingReader } from './listing-reader.js';
import { ProductProfilesService, type ProductProfile } from './product-profiles.service.js';
import { ProviderGateway } from './provider-gateway.js';
import { ResearchService, scheduleRow, stableJson, type Page } from './research.service.js';
import { buyerQuestionSets, citedPageChecks, runs, schedules, watchlist } from './schema.js';

const answersCapability = 'answers';
// Pinler fills these from the saved questions, the product and the competitors on every route.
const questionFields = ['prompt', 'brand', 'comparisonDomains'];
// These follow the product profile and the saved competitors, so a route asked with older ones still asks the question.
const questionContext = ['brand', 'comparisonDomains'];
const keywordRunLimit = 100;
const minutesIn30Days = 43200;
// Answers that cite a readable list of sources one answer at a time. Ambiguous and empty readings name no page.
const citingBuckets = ['owned-cited', 'competing-no-owned', 'other-sources', 'partial-list'];
export const citedPageWindow = { fallback: 90, min: 1, max: 365 };
const pageIdPattern = /^[0-9a-f]{64}$/;
const otherPagesDays = 365;
const otherPagesLimit = 500;

type Project = Awaited<ReturnType<ResearchService['project']>>;
type QuestionSet = typeof buyerQuestionSets.$inferSelect;
type CheckRow = typeof citedPageChecks.$inferSelect;
type PageOwner = 'project' | 'competitor' | 'other';
type Watch = typeof watchlist.$inferSelect;
type Planned = typeof schedules.$inferSelect;
type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];
type Reader = Pick<Transaction, 'select'>;
type TrackRequest = { providerId: string; capability: string; input: Record<string, unknown> };
type Tracked = { question: string; watchId: string; scheduleId: string };
type TrackOutcome = { tracked: Tracked[]; updated: Tracked[] };
type Estimate = Awaited<ReturnType<ResearchService['estimate']>>;
// keep: asked as it is. update: asked with an older product name or competitors. schedule: a watch with no schedule.
type TrackStep = { action: 'keep' | 'update' | 'schedule' | 'create'; request: TrackRequest; watch: Watch | null;
  planned: Planned[] };

interface CitedPageRow {
  url: string;
  page_id: string;
  citations: number;
  question_count: number;
  questions: string[];
  engines: string[] | null;
  competing: string[] | null;
  owner: PageOwner;
  saved_competitor: string | null;
  first_cited_at: string | Date;
  last_cited_at: string | Date;
  title: string | null;
  run_id: string;
  observation: number;
}

function hostOf(url: string) {
  try {
    return new URL(url).hostname;
  } catch {
    return null;
  }
}

function bareHost(host: string) {
  return host.toLowerCase().replace(/^www\./, '');
}

function siteHostOf(url: string | null | undefined) {
  if (!url) return null;
  const host = hostOf(url);
  if (!host) return null;
  return bareHost(host);
}

function present(values: (string | null | undefined)[]) {
  const kept: string[] = [];
  for (const value of values) {
    const text = value?.trim();
    if (!text || kept.includes(text)) continue;
    kept.push(text);
  }
  return kept;
}

function brandTerms(project: Project, profile: ProductProfile | undefined) {
  return present([profile?.name, project.name, bareHost(project.domain), siteHostOf(profile?.websiteUrl)]);
}

export function productTerms(project: Project, profile: ProductProfile | undefined): ProductTerms {
  const name = profile?.name ?? project.name;
  const hosts = present([bareHost(project.domain), siteHostOf(profile?.websiteUrl)]);
  return { name, hosts, repository: profile?.repositoryUrl ?? null };
}

function dateText(value: string | Date) {
  return new Date(value).toISOString();
}

function checkView(row: CheckRow | undefined) {
  if (!row) return null;
  return { state: row.state, linksProduct: row.linksProduct, mentionsProduct: row.mentionsProduct,
    competitorsLinked: row.competitorsLinked, competitorsMentioned: row.competitorsMentioned,
    checkedAt: row.checkedAt.toISOString() };
}

function competitorOf(row: CitedPageRow) {
  if (row.owner !== 'competitor') return null;
  return row.competing?.[0] ?? row.saved_competitor ?? null;
}

function siteList(sites: string[]) {
  if (!sites.length) return sql`array[]::text[]`;
  return sql`array[${sql.join(sites.map(site => sql`${site}`), sql`, `)}]::text[]`;
}

function pageView(row: CitedPageRow, check: CheckRow | undefined) {
  return { pageId: row.page_id, url: row.url, host: hostOf(row.url), title: row.title, citations: row.citations,
    questionCount: row.question_count, questions: row.questions, engines: row.engines ?? [], owner: row.owner,
    competitor: competitorOf(row), firstCitedAt: dateText(row.first_cited_at), lastCitedAt: dateText(row.last_cited_at),
    evidence: { runId: row.run_id, observation: row.observation }, check: checkView(check) };
}

export function citedPageDays(value?: string) {
  if (value === undefined) return citedPageWindow.fallback;
  const days = Number(value);
  const whole = /^\d+$/.test(value) && Number.isSafeInteger(days);
  const inRange = whole && days >= citedPageWindow.min && days <= citedPageWindow.max;
  if (!inRange) throw new BadRequestException('Give days as a whole number from 1 to 365.');
  return days;
}

export function citedPageOwner(value?: string) {
  if (value === undefined) return null;
  const owners: PageOwner[] = ['project', 'competitor', 'other'];
  const owner = owners.find(item => item === value);
  if (!owner) throw new BadRequestException('Give owner as project, competitor or other.');
  return owner;
}

function questionInput(options: Record<string, unknown>, question: string, brand: string, competitors: string[]) {
  const input: Record<string, unknown> = { ...options, prompt: question };
  if (brand) input.brand = brand;
  if (competitors.length) input.comparisonDomains = competitors.join(', ');
  return input;
}

// The schedules that ask exactly what the watch asks.
function schedulesOf(watch: Watch, planned: Planned[]) {
  const key = stableJson(watch.input);
  return planned.filter(item => item.providerId === watch.providerId && stableJson(item.input) === key);
}

// The answer-route watches that ask these questions, each with its schedules.
async function askedOnRoutes(db: Reader, projectId: string, questions: string[]) {
  const prompt = sql<string>`${watchlist.input}->>'prompt'`;
  const watches = await db.select().from(watchlist).where(and(eq(watchlist.projectId, projectId),
    eq(watchlist.kind, 'prompt'), eq(watchlist.capability, answersCapability), inArray(prompt, questions)))
    .orderBy(watchlist.createdAt, watchlist.id);
  const planned = await db.select().from(schedules).where(and(eq(schedules.projectId, projectId),
    eq(schedules.capability, answersCapability)));
  return watches.map(watch => ({ watch, planned: schedulesOf(watch, planned) }));
}

// A question taken off the list stops costing runs: the schedules that ask it are paused, never deleted, so they can
// be resumed under Schedules.
async function pauseRoutes(tx: Transaction, projectId: string, removed: string[]) {
  if (!removed.length) return 0;
  const asked = await askedOnRoutes(tx, projectId, removed);
  const planned = asked.flatMap(item => item.planned);
  const running = planned.filter(item => item.enabled);
  const ids = [...new Set(running.map(item => item.id))];
  if (!ids.length) return 0;
  const paused = await tx.update(schedules).set({ enabled: false })
    .where(and(eq(schedules.projectId, projectId), inArray(schedules.id, ids))).returning({ id: schedules.id });
  return paused.length;
}

function routeKey(input: Record<string, unknown>) {
  const kept = Object.entries(input).filter(([field]) => !questionContext.includes(field));
  return stableJson(Object.fromEntries(kept));
}

// What the route already asks the question with: the watch Pinler reuses and the schedules that run it. A watch on a
// schedule comes first, then one with the current product name and competitors.
function trackStep(request: TrackRequest, watches: Watch[], planned: Planned[]): TrackStep {
  const key = routeKey(request.input);
  const exact = stableJson(request.input);
  const asking = watches.filter(watch => routeKey(watch.input) === key);
  const routed = asking.map(watch => ({ watch, planned: schedulesOf(watch, planned) }));
  const scheduled = routed.filter(item => item.planned.length > 0);
  const current = scheduled.find(item => stableJson(item.watch.input) === exact);
  if (current) return { action: 'keep', request, ...current };
  const [outdated] = scheduled;
  if (outdated) return { action: 'update', request, ...outdated };
  const [unscheduled] = routed;
  if (unscheduled) return { action: 'schedule', request, ...unscheduled };
  return { action: 'create', request, watch: null, planned: [] };
}

async function trackingPlan(db: Reader, projectId: string, providerId: string, requests: TrackRequest[]) {
  const watches = await db.select().from(watchlist).where(and(eq(watchlist.projectId, projectId),
    eq(watchlist.kind, 'prompt'), eq(watchlist.providerId, providerId), eq(watchlist.capability, answersCapability)))
    .orderBy(watchlist.createdAt, watchlist.id);
  const planned = await db.select().from(schedules).where(and(eq(schedules.projectId, projectId),
    eq(schedules.providerId, providerId), eq(schedules.capability, answersCapability)))
    .orderBy(schedules.createdAt, schedules.id);
  return requests.map(request => trackStep(request, watches, planned));
}

function startsTracking(step: TrackStep) {
  return step.action === 'create' || step.action === 'schedule';
}

async function addSchedule(tx: Transaction, projectId: string, request: TrackRequest, intervalMinutes: number) {
  const [schedule] = await tx.insert(schedules).values(scheduleRow(projectId, { ...request, intervalMinutes })).returning();
  return schedule!.id;
}

async function startTracking(tx: Transaction, projectId: string, request: TrackRequest, intervalMinutes: number) {
  const question = String(request.input.prompt);
  const [watch] = await tx.insert(watchlist).values({ projectId, ...request, kind: 'prompt',
    name: question.slice(0, 160) }).returning();
  const scheduleId = await addSchedule(tx, projectId, request, intervalMinutes);
  return { question, watchId: watch!.id, scheduleId };
}

// A watch whose schedule was never made keeps its place and gets one.
async function scheduleWatch(tx: Transaction, projectId: string, watch: Watch, request: TrackRequest,
  intervalMinutes: number) {
  await tx.update(watchlist).set({ input: request.input }).where(eq(watchlist.id, watch.id));
  const scheduleId = await addSchedule(tx, projectId, request, intervalMinutes);
  return { question: String(request.input.prompt), watchId: watch.id, scheduleId };
}

// The watch and its schedules keep their timing and take the current product name and competitors.
async function updateTracking(tx: Transaction, watch: Watch, planned: Planned[], request: TrackRequest) {
  const ids = planned.map(item => item.id);
  await tx.update(watchlist).set({ input: request.input }).where(eq(watchlist.id, watch.id));
  await tx.update(schedules).set({ input: request.input }).where(inArray(schedules.id, ids));
  return { question: String(request.input.prompt), watchId: watch.id, scheduleId: ids[0]! };
}

async function applyStep(tx: Transaction, projectId: string, step: TrackStep, intervalMinutes: number) {
  if (!step.watch) return startTracking(tx, projectId, step.request, intervalMinutes);
  if (step.action === 'schedule') return scheduleWatch(tx, projectId, step.watch, step.request, intervalMinutes);
  return updateTracking(tx, step.watch, step.planned, step.request);
}

function trackingView(input: TrackBuyerQuestionsDto, revision: number, plan: TrackStep[], estimate: Estimate,
  outcome: TrackOutcome) {
  const toTrack = plan.filter(startsTracking).length;
  const toUpdate = plan.filter(step => step.action === 'update').length;
  const runs = toTrack * minutesIn30Days / input.intervalMinutes;
  const runsPer30Days = Math.round(runs * 10) / 10;
  return { providerId: input.providerId, revision, questions: plan.length, toTrack, toUpdate,
    alreadyTracked: plan.length - toTrack, intervalMinutes: input.intervalMinutes, runsPer30Days,
    estimate: { meteredRuns: estimate.meteredRuns, plannedCalls: estimate.plannedCalls, cost: estimate.cost },
    ...outcome };
}

@Injectable()
export class BuyerQuestionsService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ResearchService) private readonly research: ResearchService,
    @Inject(ProviderGateway) private readonly providers: ProviderGateway,
    @Inject(ProductProfilesService) private readonly profiles: ProductProfilesService,
    @Inject(ListingReader) private readonly reader: ListingReader) {}

  private get db() {
    return this.storage.db;
  }

  private async stored(projectId: string): Promise<QuestionSet | undefined> {
    const [row] = await this.db.select().from(buyerQuestionSets).where(eq(buyerQuestionSets.projectId, projectId));
    return row;
  }

  // Each question with the answer routes that already ask it on a schedule.
  private async routes(projectId: string, questions: string[]) {
    const byQuestion = new Map<string, unknown[]>();
    if (!questions.length) return byQuestion;
    for (const { watch, planned } of await askedOnRoutes(this.db, projectId, questions)) {
      const [schedule] = planned;
      const route = { watchId: watch.id, providerId: watch.providerId, engine: watch.input.engine ?? null,
        model: watch.input.model ?? null, scheduleId: schedule?.id ?? null, intervalMinutes: schedule?.intervalMinutes ?? null,
        enabled: schedule?.enabled ?? null, nextRunAt: schedule?.nextRunAt?.toISOString() ?? null };
      const question = String(watch.input.prompt);
      const list = byQuestion.get(question) ?? [];
      list.push(route);
      byQuestion.set(question, list);
    }
    return byQuestion;
  }

  private async view(projectId: string, row: QuestionSet | undefined) {
    const questions = row?.questions ?? [];
    const routes = await this.routes(projectId, questions);
    return { revision: row?.revision ?? 0, competitors: row?.competitors ?? [],
      questions: questions.map(question => ({ question, routes: routes.get(question) ?? [] })),
      updatedAt: row?.updatedAt.toISOString() ?? null };
  }

  async read(tenant: string, projectId: string) {
    await this.research.project(tenant, projectId);
    return this.view(projectId, await this.stored(projectId));
  }

  // Saved whole, so the list a person sees is the list that is kept. A stale revision is refused.
  async save(tenant: string, projectId: string, input: BuyerQuestionsDto) {
    await this.research.project(tenant, projectId);
    const unreadable = input.competitors.filter(item => !competitorHost(item));
    if (unreadable.length) throw new BadRequestException('Give each competitor as its site, such as acme.com.');
    const questions = uniqueQuestions(input.questions);
    const competitors = uniqueCompetitors(input.competitors);
    const stale = new ConflictException('The buyer questions changed since you opened them. Open them again, then save.');
    const saved = await this.db.transaction(async tx => {
      const [current] = await tx.select().from(buyerQuestionSets).where(eq(buyerQuestionSets.projectId, projectId))
        .for('update');
      if (!current) {
        if (input.revision !== 0) throw stale;
        const [created] = await tx.insert(buyerQuestionSets).values({ projectId, questions, competitors })
          .onConflictDoNothing().returning();
        if (!created) throw stale;
        return { row: created, paused: 0 };
      }
      if (current.revision !== input.revision) throw stale;
      const same = stableJson(current.questions) === stableJson(questions)
        && stableJson(current.competitors) === stableJson(competitors);
      if (same) return { row: current, paused: 0 };
      const [updated] = await tx.update(buyerQuestionSets).set({ questions, competitors, revision: current.revision + 1,
        updatedAt: new Date() }).where(eq(buyerQuestionSets.projectId, projectId)).returning();
      const removed = current.questions.filter(question => !questions.includes(question));
      const paused = await pauseRoutes(tx, projectId, removed);
      return { row: updated!, paused };
    });
    const view = await this.view(projectId, saved.row);
    return { ...view, paused: saved.paused };
  }

  private async keywordIdeas(projectId: string) {
    const sources = await this.db.select({ id: runs.id, observations: runs.observations }).from(runs)
      .where(and(eq(runs.projectId, projectId), eq(runs.status, 'completed'), inArray(runs.capability, keywordCapabilities)))
      .orderBy(desc(runs.completedAt), desc(runs.id)).limit(keywordRunLimit);
    const best = new Map<string, KeywordIdea>();
    for (const run of sources) {
      for (const observation of run.observations) {
        const candidate = candidateFrom(run.id, observation);
        if (!candidate) continue;
        const { keyword, volume } = candidate.evidence;
        const key = textKey(keyword);
        const kept = best.get(key);
        if (kept && kept.score >= candidate.score) continue;
        best.set(key, { keyword, volume, score: candidate.score, runId: run.id });
      }
    }
    return { ideas: [...best.values()], runs: sources.length };
  }

  // Suggestions only: nothing is saved until the person keeps the questions they want.
  async suggest(tenant: string, projectId: string, input: SuggestBuyerQuestionsDto) {
    const project = await this.research.project(tenant, projectId);
    const profile = await this.profiles.find(tenant, projectId);
    const row = await this.stored(projectId);
    const { ideas, runs: keywordRuns } = await this.keywordIdeas(projectId);
    const categories = profile?.categories ?? [];
    const competitors = row?.competitors ?? [];
    const nothingToGoOn = !ideas.length && !categories.length && !competitors.length;
    if (nothingToGoOn) {
      throw new ConflictException('Run keyword research, fill in the product profile or name competitors first. '
        + 'Suggestions come from them.');
    }
    const suggestions = suggestQuestions({ keywords: ideas, categories, kind: profile?.kind ?? null, competitors,
      brandTerms: brandTerms(project, profile), saved: row?.questions ?? [], language: project.language,
      limit: input.limit ?? buyerQuestionLimits.defaultSuggestions });
    return { suggestions, sources: { keywordRuns, categories: categories.length, competitors: competitors.length } };
  }

  // Asks every saved question on one answer route at a fixed interval. Without confirm it schedules nothing and says
  // what that costs; the estimate is kept with the project's other estimates.
  async track(tenant: string, projectId: string, input: TrackBuyerQuestionsDto) {
    const unpinned = input.confirm && input.revision === undefined;
    if (unpinned) throw new BadRequestException('Give the revision from the preview to confirm.');
    const project = await this.research.project(tenant, projectId);
    const row = await this.stored(projectId);
    const questions = row?.questions ?? [];
    if (!questions.length) throw new ConflictException('Save buyer questions first, then track them.');
    const revision = row?.revision ?? 0;
    // A confirm schedules the list the person previewed, never one saved since.
    const changed = new ConflictException('The buyer questions changed since the preview. Preview again, then schedule.');
    const moved = input.confirm && input.revision !== revision;
    if (moved) throw changed;
    const options = input.options ?? {};
    const filled = questionFields.filter(field => Object.hasOwn(options, field));
    if (filled.length) {
      throw new BadRequestException('Leave out ' + filled.join(', ') + ': Pinler fills them from the saved questions.');
    }
    const profile = await this.profiles.find(tenant, projectId);
    const brand = profile?.name ?? project.name;
    const competitors = row?.competitors ?? [];
    const requests = questions.map(question => ({ providerId: input.providerId, capability: answersCapability,
      input: questionInput(options, question, brand, competitors) }));
    const first = requests[0]!;
    await this.providers.assertAvailable(tenant, first, project);
    if (this.providers.sampleFields(tenant, first).length) {
      throw new BadRequestException('Track questions on a live answer route. An import only records an answer you already have.');
    }
    const plan = await trackingPlan(this.db, projectId, input.providerId, requests);
    const estimate = await this.research.estimate(tenant, projectId, first);
    if (!input.confirm) return trackingView(input, revision, plan, estimate, { tracked: [], updated: [] });
    // Confirms for one project take turns on its question list, so two at once never schedule a question twice.
    const done = await this.db.transaction(async tx => {
      const [locked] = await tx.select({ revision: buyerQuestionSets.revision }).from(buyerQuestionSets)
        .where(eq(buyerQuestionSets.projectId, projectId)).for('update');
      if (locked?.revision !== input.revision) throw changed;
      const current = await trackingPlan(tx, projectId, input.providerId, requests);
      const outcome: TrackOutcome = { tracked: [], updated: [] };
      for (const step of current) {
        if (step.action === 'keep') continue;
        const applied = await applyStep(tx, projectId, step, input.intervalMinutes);
        if (startsTracking(step)) outcome.tracked.push(applied);
        if (step.action === 'update') outcome.updated.push(applied);
      }
      return { current, outcome };
    });
    return trackingView(input, revision, done.current, estimate, done.outcome);
  }

  // Every source address the project's answers cited, without the part after "#", which only scrolls the page. A page
  // belongs to a competitor when the answer's run named that competitor, or when its site is one of the saved
  // competitors, so pages cited before a competitor was saved count as theirs too.
  private citations(tenant: string, projectId: string, days: number | null, competitors: string[]) {
    let window = sql``;
    if (days !== null) window = sql`and created_at >= now() - make_interval(days => ${days})`;
    return sql`with scoped_projects as (select id, domain from projects where id=${projectId} and tenant=${tenant}),
      ${classifiedAnswers},
      samples as (
        select id, question, engine, created_at from classified
        where bucket in (${sql.join(citingBuckets.map(bucket => sql`${bucket}`), sql`, `)}) ${window}
      ), cites as (
        select s.id as run_id, s.question, s.engine, s.created_at, (c.ordinal - 1)::int as observation,
          split_part(c.o->>'url', '#', 1) as url, nullif(trim(c.o->>'label'), '') as title,
          c.o->'details'->>'relationship' as relationship, lower(c.o->'details'->>'matchedDomain') as matched,
          regexp_replace(lower(substring(c.o->>'url' from '^https?://([^/:?#]+)')), '^www\.', '') as site
        from samples s join research_runs r on r.id = s.id
          cross join lateral jsonb_array_elements(r.observations) with ordinality c(o, ordinal)
        where c.o->>'kind' = 'citation' and c.o->>'url' ~* '^https?://[^/#?]+'
      ), grouped as (
        select url, site, encode(sha256(convert_to(url, 'UTF8')), 'hex') as page_id, count(*)::int as citations,
          count(distinct question)::int as question_count,
          (array_agg(distinct question))[1:10] as questions,
          array_agg(distinct engine) filter (where engine is not null) as engines,
          array_agg(distinct matched) filter (where relationship = 'competing' and matched is not null) as competing,
          bool_or(relationship = 'project') as cites_project, bool_or(relationship = 'competing') as cites_competing,
          min(created_at) as first_cited_at, max(created_at) as last_cited_at,
          (array_agg(title order by created_at desc) filter (where title is not null))[1] as title,
          (array_agg(run_id order by created_at desc, observation))[1] as run_id,
          (array_agg(observation order by created_at desc, observation))[1] as observation
        from cites group by url, site
      ), pages as (
        select g.url, g.page_id, g.citations, g.question_count, g.questions, g.engines, g.competing, g.first_cited_at,
          g.last_cited_at, g.title, g.run_id, g.observation, saved.site as saved_competitor,
          case when g.cites_project then 'project'
            when g.cites_competing or saved.site is not null then 'competitor' else 'other' end as owner
        from grouped g left join lateral (
          select listed.site from unnest(${siteList(competitors)}) as listed(site)
          where g.site = listed.site or right(g.site, length(listed.site) + 1) = '.' || listed.site
          limit 1
        ) saved on true
      )`;
  }

  async citedPages(tenant: string, projectId: string, days: number, owner: PageOwner | null, page: Page) {
    await this.research.project(tenant, projectId);
    const competitors = (await this.stored(projectId))?.competitors ?? [];
    let onlyOwner = sql``;
    if (owner) onlyOwner = sql`where owner = ${owner}`;
    const [report] = await this.db.select({ total: sql<number>`report.total`, rows: sql<CitedPageRow[]>`report.rows` })
      .from(sql`(${this.citations(tenant, projectId, days, competitors)}, listed as (select * from pages ${onlyOwner}),
        shown as (select * from listed order by question_count desc, citations desc, last_cited_at desc, url
          limit ${page.limit} offset ${page.offset})
        select (select count(*)::int from listed) as total,
          coalesce((select jsonb_agg(to_jsonb(shown) order by question_count desc, citations desc, last_cited_at desc, url)
            from shown), '[]'::jsonb) as rows) report`);
    const rows = report?.rows ?? [];
    const ids = rows.map(row => row.page_id);
    let checks: CheckRow[] = [];
    if (ids.length) {
      checks = await this.db.select().from(citedPageChecks).where(and(eq(citedPageChecks.projectId, projectId),
        inArray(citedPageChecks.pageId, ids)));
    }
    const total = report?.total ?? 0;
    const pages = rows.map(row => pageView(row, checks.find(check => check.pageId === row.page_id)));
    return { days, total, limit: page.limit, offset: page.offset, pages };
  }

  async competitors(projectId: string) {
    return (await this.stored(projectId))?.competitors ?? [];
  }

  // Pages on sites that are neither the project's nor a saved competitor's, cited in the last year, cited for the most
  // questions first, with their latest reading. These are the pages where a mention can still be earned.
  async otherSitePages(tenant: string, projectId: string) {
    const competitors = await this.competitors(projectId);
    const [report] = await this.db.select({ rows: sql<CitedPageRow[]>`report.rows` })
      .from(sql`(${this.citations(tenant, projectId, otherPagesDays, competitors)},
        shown as (select * from pages where owner = 'other'
          order by question_count desc, citations desc, last_cited_at desc, url limit ${otherPagesLimit})
        select coalesce((select jsonb_agg(to_jsonb(shown)) from shown), '[]'::jsonb) as rows) report`);
    const rows = report?.rows ?? [];
    const ids = rows.map(row => row.page_id);
    let checks: CheckRow[] = [];
    if (ids.length) {
      checks = await this.db.select().from(citedPageChecks).where(and(eq(citedPageChecks.projectId, projectId),
        inArray(citedPageChecks.pageId, ids)));
    }
    return rows.map(row => pageView(row, checks.find(check => check.pageId === row.page_id)));
  }

  // Reads a page the project's answers cited, from its own site only, and keeps what it says about the product.
  async checkPage(tenant: string, projectId: string, pageId: string) {
    const project = await this.research.project(tenant, projectId);
    const missing = new NotFoundException('This page is not among the pages answers cited for this project.');
    if (!pageIdPattern.test(pageId)) throw missing;
    const [found] = await this.db.select({ url: sql<string>`found.url` }).from(sql`(${this.citations(tenant, projectId, null, [])}
      select url from pages where page_id = ${pageId} limit 1) found`);
    const url = found?.url;
    if (!url) throw missing;
    const profile = await this.profiles.find(tenant, projectId);
    const row = await this.stored(projectId);
    const read = await this.reader.document(url, new URL(url).origin);
    let findings: PageFindings = { linksProduct: false, mentionsProduct: false, competitorsLinked: [],
      competitorsMentioned: [] };
    if (read.state === 'found') {
      findings = pageFindings(read.body, read.url, productTerms(project, profile), row?.competitors ?? []);
    }
    const values = { projectId, pageId, url, state: read.state, ...findings, checkedAt: new Date() };
    const [saved] = await this.db.insert(citedPageChecks).values(values).onConflictDoUpdate({
      target: [citedPageChecks.projectId, citedPageChecks.pageId], set: { ...findings, url, state: read.state,
        checkedAt: values.checkedAt } }).returning();
    return { pageId, url, check: checkView(saved) };
  }
}
