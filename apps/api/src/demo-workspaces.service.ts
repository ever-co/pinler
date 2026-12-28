import { Inject, Injectable, Logger, type BeforeApplicationShutdown, type OnApplicationBootstrap } from '@nestjs/common';
import { inArray, min, sql } from 'drizzle-orm';
import { auditServedPages, servedResponse, type PageFetcher } from '@ever-pinler/providers';
import { prepareSubmission } from '@ever-pinler/destinations';
import { removeTenantData } from './anonymous-workspaces.js';
import { ResearchDatabase } from './database.js';
import { DemoMode, demoRoles } from './demo.js';
import {
  agencyClients, agencyOwnProject, agencyReportTitle, engines, founderProfile, founderProject, marketingProject,
  type DemoProject, type PageVersion, type Stage,
} from './demo-content.js';
import { DestinationsService } from './destinations.service.js';
import { ProviderGateway } from './provider-gateway.js';
import { seriesFor } from './research.service.js';
import { reportFilters } from './saved-view-input.js';
import {
  actions, agencyReports, agencySources, briefs, productProfiles, projects, runs, savedViews, submissionEvents, submissions,
  watchlist, type actionStates, type SubmissionState,
} from './schema.js';
import { actionPlan } from './worker.service.js';

type Transaction = Parameters<Parameters<ResearchDatabase['db']['transaction']>[0]>[0];
type Project = typeof projects.$inferSelect;
type Run = typeof runs.$inferSelect;
type ActionState = typeof actionStates[number];

const minuteMs = 60_000;
const dayMs = 24 * 60 * minuteMs;
// The oldest seeded project is created exactly this long before the reset, which dates the last reset.
export const seedSpanDays = 56;
const checkEveryMs = 10 * minuteMs;
const roleTenant = (id: typeof demoRoles[number]['id']) => demoRoles.find(role => role.id === id)!.tenant;
const before = (now: Date, days: number, minutes = 0) => new Date(now.getTime() - days * dayMs + minutes * minuteMs);
const isoDate = (date: Date) => date.toISOString().slice(0, 10);

function escape(text: string) {
  return text.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}

function pageHtml(domain: string, path: string, page: PageVersion) {
  const head = [`<title>${escape(page.title)}</title>`, `<link rel="canonical" href="https://${domain}${path}">`];
  if (page.description) head.push(`<meta name="description" content="${escape(page.description)}">`);
  if (page.robots) head.push(`<meta name="robots" content="${page.robots}">`);
  if (page.structuredData) head.push(`<script type="application/ld+json">${page.structuredData}</script>`);
  const headings = page.headings.map(heading => `<h1>${escape(heading)}</h1>`).join('');
  const links = page.links.map(link => `<a href="${link}">${escape(link)}</a>`).join(' ');
  return `<!doctype html><html lang="en"><head>${head.join('')}</head><body>${headings}<p>${escape(page.body)}</p>`
    + `<nav>${links}</nav></body></html>`;
}

// Serves the invented site as it was at one audit, so the real audit runs without any network request.
function servedSite(content: DemoProject, version: number): PageFetcher {
  return async url => {
    const found = url.hostname === content.domain ? content.pages.find(page => page.path === url.pathname) : undefined;
    if (url.pathname === '/robots.txt') return servedResponse(200, 'User-agent: *\nAllow: /\n', 'text/plain');
    if (!found) return servedResponse(404, 'Not found', 'text/plain');
    const page = found.versions[Math.min(version, found.versions.length - 1)]!;
    return servedResponse(200, pageHtml(content.domain, found.path, page), 'text/html; charset=utf-8');
  };
}

function stageAt(content: DemoProject, week: number, engine: number): Stage {
  if (week >= content.citedFrom[engine]!) return 'cited';
  if (week >= content.mentionedFrom[engine]!) return 'mentioned';
  return 'absent';
}

@Injectable()
export class DemoWorkspaces implements OnApplicationBootstrap, BeforeApplicationShutdown {
  private readonly logger = new Logger(DemoWorkspaces.name);
  private timer?: NodeJS.Timeout;
  private pending?: Promise<unknown>;

  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(DemoMode) private readonly demo: DemoMode,
    @Inject(ProviderGateway) private readonly providers: ProviderGateway,
    @Inject(DestinationsService) private readonly destinations: DestinationsService) {}

  async onApplicationBootstrap() {
    if (!this.demo.enabled) return;
    // The first boot serves requests only once the demo workspaces hold their data.
    await this.resetIfDue();
    this.timer = setInterval(() => this.check(), checkEveryMs);
    this.timer.unref();
  }

  async beforeApplicationShutdown() {
    if (this.timer) clearInterval(this.timer);
    await this.pending;
  }

  private check() {
    if (this.pending) return;
    this.pending = this.resetIfDue()
      .catch(() => this.logger.error('The demo workspaces could not be reset. They will be checked again.'))
      .finally(() => { this.pending = undefined; });
  }

  // Replaces everything the demo roles hold, visitors' changes included, once the reset interval has passed.
  async resetIfDue(now = new Date()) {
    const tenants = this.demo.tenants;
    return this.storage.db.transaction(async tx => {
      await tx.execute(sql`select pg_advisory_xact_lock(hashtext('ever-pinler-demo-reset'))`);
      const [row] = await tx.select({ oldest: min(projects.createdAt) }).from(projects).where(inArray(projects.tenant, tenants));
      const oldest = row?.oldest;
      const resetAt = oldest ? oldest.getTime() + seedSpanDays * dayMs : null;
      const fresh = resetAt !== null && now.getTime() - resetAt < this.demo.resetHours * 60 * minuteMs;
      if (fresh) return false;
      for (const tenant of tenants) await removeTenantData(tx, tenant);
      await this.seed(tx, now);
      this.logger.log('The demo workspaces were reset.');
      return true;
    });
  }

  private async seed(tx: Transaction, now: Date) {
    const marketing = await this.project(tx, roleTenant('marketing-lead'), marketingProject, now, 0);
    await this.research(tx, marketing, marketingProject, now, true);

    const agencyTenant = roleTenant('agency-strategist');
    const [agency] = await tx.insert(projects).values({ tenant: agencyTenant, ...agencyOwnProject, createdAt: before(now, seedSpanDays) })
      .returning();
    const clients: Project[] = [];
    for (const [index, content] of agencyClients.entries()) {
      const client = await this.project(tx, agencyTenant, content, now, index + 1);
      await this.research(tx, client, content, now, false);
      clients.push(client);
    }
    const [report] = await tx.insert(agencyReports).values({ ownerProjectId: agency!.id, ownerTenant: agencyTenant,
      title: agencyReportTitle, createdAt: before(now, 30) }).returning();
    const sources = [...clients, marketing].map((project, index) => ({ reportId: report!.id, projectId: project.id,
      approvedByTenant: project.tenant, dataset: 'answer-citation-evidence' as const, label: project.name,
      approvedAt: before(now, 30 - index) }));
    await tx.insert(agencySources).values(sources);

    const founder = await this.project(tx, roleTenant('founder'), founderProject, now, 0);
    await this.research(tx, founder, founderProject, now, false);
    await this.submissions(tx, founder, now);
  }

  private async project(tx: Transaction, tenant: string, content: DemoProject, now: Date, order: number) {
    const { name, domain, market, language } = content;
    const [row] = await tx.insert(projects).values({ tenant, name, domain, market, language,
      createdAt: before(now, seedSpanDays, order) }).returning();
    return row!;
  }

  private async insertRun(tx: Transaction, project: Project, request: { providerId: string; capability: string; input: Record<string, unknown> },
    result: Pick<Run, 'observations' | 'recommendations'>, createdAt: Date) {
    const series = seriesFor(project, request, this.providers.sampleFields(project.tenant, request));
    const [row] = await tx.insert(runs).values({ projectId: project.id, ...request, series, status: 'completed',
      observations: result.observations, recommendations: result.recommendations, createdAt, startedAt: createdAt,
      completedAt: new Date(createdAt.getTime() + 4000) }).returning();
    return row!;
  }

  private async research(tx: Transaction, project: Project, content: DemoProject, now: Date, withViews: boolean) {
    const latestAnswers = new Map<string, Run>();
    const scope = { domain: project.domain, market: project.market, language: project.language, tenant: project.tenant };
    for (let week = 0; week < content.weeks; week++) {
      for (const [engineIndex, engine] of engines.slice(0, content.mentionedFrom.length).entries()) {
        const stage = stageAt(content, week, engineIndex);
        for (const [questionIndex, question] of content.questions.entries()) {
          const observedAt = before(now, content.firstSampleDaysAgo - week * 7 - engineIndex, -37 * questionIndex);
          const citations = [...question.sources];
          if (stage === 'cited') citations.unshift('https://' + content.domain + question.ownPage);
          const input: Record<string, unknown> = { prompt: question.prompt, engine: engine.name, answer: question.answers[stage],
            citations: citations.join('\n'), brand: content.brand, comparisonDomains: content.competitors.join(', '),
            observedAt: observedAt.toISOString() };
          if (engine.model) input.model = engine.model;
          const request = { providerId: 'answer-evidence', capability: 'answers', input };
          const result = await this.providers.collect(request, scope);
          const run = await this.insertRun(tx, project, request, result, new Date(observedAt.getTime() + 2 * minuteMs));
          latestAnswers.set(question.prompt + '\0' + engine.name, run);
        }
      }
    }
    const audits: Run[] = [];
    for (const [version, daysAgo] of content.auditDaysAgo.entries()) {
      const input = { url: 'https://' + content.domain + '/', maxPages: 10, discovery: 'links' };
      const context = { domain: project.domain, market: project.market, language: project.language, tenantId: project.tenant };
      const result = await auditServedPages(input, context, servedSite(content, version));
      audits.push(await this.insertRun(tx, project, { providerId: 'page-audit', capability: 'audit', input }, result, before(now, daysAgo)));
    }
    await this.plan(tx, project, audits, [...latestAnswers.values()]);
    const latestAudit = audits.at(-1)!;
    const latestRun = [...latestAnswers.values()].at(-1)!;
    for (const run of [latestAudit, latestRun]) {
      await tx.insert(briefs).values({ projectId: project.id, runId: run.id, title: project.name + ' · ' + run.capability + ' research brief',
        createdAt: new Date(run.createdAt.getTime() + 10 * minuteMs) });
    }
    await tx.insert(watchlist).values([
      ...content.questions.map(question => ({ projectId: project.id, name: question.prompt.slice(0, 160), kind: 'prompt' as const,
        providerId: 'answer-evidence', capability: 'answers',
        input: { prompt: question.prompt, engine: engines[0]!.name, brand: content.brand },
        sourceRunId: latestAnswers.get(question.prompt + '\0' + engines[0]!.name)?.id ?? null })),
      { projectId: project.id, name: 'Site audit from the home page', kind: 'page' as const, providerId: 'page-audit', capability: 'audit',
        input: { url: 'https://' + content.domain + '/', maxPages: 10, discovery: 'links' }, sourceRunId: latestAudit.id },
    ]);
    if (withViews) await this.views(tx, project, audits, now);
  }

  // The first audit's findings become the action plan: the ones the latest audit no longer reports are verified.
  private async plan(tx: Transaction, project: Project, audits: Run[], answers: Run[]) {
    const first = audits[0]!;
    const latest = audits.at(-1)!;
    const remaining = new Set(latest.recommendations.map(item => item.title));
    const rows: (typeof actions.$inferInsert)[] = actionPlan(project.id, first.id, first.recommendations).map((row, index) => {
      const fixed = !remaining.has(row.title);
      const status: ActionState = fixed ? 'verified' : index % 2 === 0 ? 'in_progress' : 'open';
      return { ...row, status, owner: status === 'open' ? null : 'Web team', verificationRunId: fixed ? latest.id : null,
        createdAt: first.completedAt!, updatedAt: fixed ? latest.completedAt! : first.completedAt! };
    });
    const withAdvice = answers.filter(run => run.recommendations.length);
    for (const [index, run] of withAdvice.entries()) {
      const status: ActionState = index === 0 ? 'dismissed' : 'open';
      rows.push(...actionPlan(project.id, run.id, run.recommendations).map(row => ({ ...row, status, owner: null,
        verificationRunId: null, createdAt: run.completedAt!, updatedAt: run.completedAt! })));
    }
    if (rows.length) await tx.insert(actions).values(rows);
  }

  private async views(tx: Transaction, project: Project, audits: Run[], now: Date) {
    const answerWindows = reportFilters('answer-cohorts', { baselineFrom: isoDate(before(now, seedSpanDays)),
      baselineTo: isoDate(before(now, 29)), currentFrom: isoDate(before(now, 28)), currentTo: isoDate(now) });
    const auditPair = reportFilters('audit-history', { baselineId: audits[0]!.id, currentId: audits.at(-1)!.id });
    await tx.insert(savedViews).values([
      { projectId: project.id, name: 'Brand in answers, before and after the guide rewrite', report: 'answer-cohorts', filters: answerWindows,
        createdAt: before(now, 2), updatedAt: before(now, 2) },
      { projectId: project.id, name: 'Site fixes since the first audit', report: 'audit-history', filters: auditPair,
        createdAt: before(now, 5), updatedAt: before(now, 5) },
    ]);
  }

  // Lists the founder's product on destinations that take a form or an issue, at every step from draft to listed.
  private async submissions(tx: Transaction, project: Project, now: Date) {
    await tx.insert(productProfiles).values({ projectId: project.id, ...founderProfile, createdAt: before(now, 25), updatedAt: before(now, 25) });
    const chosen = this.destinations.search({ limit: 1000, offset: 0 })
      .filter(item => item.accepts.includes(founderProfile.kind) && item.automation !== 'closed')
      .filter(item => ['web-form', 'github-issue'].includes(item.method))
      .filter(item => !this.destinations.playbook(item.id).requires.length)
      .slice(0, 7);
    const journeys: SubmissionState[][] = [
      ['draft', 'approved', 'sent', 'accepted', 'listed'], ['draft', 'approved', 'sent', 'accepted'], ['draft', 'approved', 'sent'],
      ['draft', 'approved'], ['draft'], ['draft', 'approved', 'sent', 'declined'], ['draft', 'skipped'],
    ];
    for (const [index, item] of chosen.entries()) {
      const playbook = this.destinations.playbook(item.id);
      const prepared = prepareSubmission({ playbook, profile: founderProfile, section: null, file: null, entry: null,
        facts: { repository: null, openSource: founderProfile.openSource }, now: before(now, 24 - index) });
      const planned = journeys[index]!;
      const journey = prepared.problems.length ? ['draft' as const] : planned;
      const state = journey.at(-1)!;
      const startedAt = before(now, 24 - index * 2);
      const stepAt = (step: number) => new Date(startedAt.getTime() + step * 2 * dayMs);
      const approved = journey.includes('approved');
      const sent = journey.includes('sent');
      const [row] = await tx.insert(submissions).values({ projectId: project.id, destinationId: playbook.id,
        destinationRevision: playbook.revision, profileRevision: 1, state, route: sent ? 'manual' : null, change: prepared.change,
        contentHash: prepared.hash, problems: prepared.problems, sections: prepared.sections.map(section => section.heading),
        approvedHash: approved ? prepared.hash : null, approvedAt: approved ? stepAt(1) : null,
        createdAt: startedAt, updatedAt: stepAt(journey.length - 1) }).returning();
      await tx.insert(submissionEvents).values(journey.map((step, position) => ({ submissionId: row!.id,
        kind: step === 'draft' ? 'prepared' : step, state: step, createdAt: stepAt(position),
        detail: step === 'draft' ? { contentHash: prepared.hash, problems: prepared.problems.length } : { from: journey[position - 1] } })));
    }
  }
}
