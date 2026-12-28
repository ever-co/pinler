import { createHash, createHmac, randomBytes, timingSafeEqual } from 'node:crypto';
import { isIPv4, isIPv6 } from 'node:net';
import {
  BadRequestException, ForbiddenException, HttpException, HttpStatus, Inject, Injectable, Logger,
  type BeforeApplicationShutdown, type OnApplicationBootstrap,
} from '@nestjs/common';
import { and, count, eq, gt, inArray, isNull, lt, or, sql } from 'drizzle-orm';
import type { PgUpdateSetSource } from 'drizzle-orm/pg-core';
import { isPersonalTenant, personalTenant } from './account-tenant.js';
import { anonymousWorkspaces, authSession, authUser } from './auth-schema.js';
import { ResearchDatabase } from './database.js';
import {
  actions, agencyReports, agencySources, alertJobs, alertRules, briefs, buyerQuestionSets, citedPageChecks,
  contentArticleClicks, contentArticles, contentArticleVersions, contentCmsConnections, contentCmsPosts, contentCmsSyncs,
  contentDeliveries, contentHeadlines, contentIndexChecks, contentIndexPings, contentLinkPages, contentLinkRefreshes,
  contentPageRows, contentPageSets, contentRepositories, contentRepositoryFiles, contentRepositorySyncs, contentSettings,
  contentSites, contentToolJobs, contentWebhooks, contentWritingJobs, estimates, mentionPitches, mentionProspects,
  monthlyUsage, outreachReplies, outreachSettings, outreachThreads, pressReleases, productProfiles, projectOwnership, projects,
  providerConnections, researchAlerts, runs, savedViews, schedules, submissionCampaigns, submissionCampaignTargets,
  submissionEvents, submissions, watchlist,
} from './schema.js';

type Database = ResearchDatabase['db'];
type Transaction = Parameters<Parameters<Database['transaction']>[0]>[0];
type Writer = Database | Transaction;

export const anonymousLifetimeDays = 7;
// What a visitor can do before signing up. Every run is free: personal tenants never use the operator's provider keys.
export const anonymousQuota = { projects: 3, runs: 10, auditPages: 10 };
const perAddressHour = 3;
const perAddressDay = 10;
const challengeSeconds = 300;
const reservationMinutes = 10;

function integer(name: string, fallback: number, min: number, max: number) {
  const value = process.env[name];
  if (value === undefined || value === '') return fallback;
  const parsed = Number(value);
  if (!Number.isSafeInteger(parsed) || parsed < min || parsed > max) throw new Error('Invalid ' + name + '.');
  return parsed;
}

export function leadingZeroBits(digest: Buffer) {
  let bits = 0;
  for (const byte of digest) {
    if (byte === 0) {
      bits += 8;
      continue;
    }
    return bits + Math.clz32(byte) - 24;
  }
  return bits;
}

function ipv6Groups(address: string) {
  const [head = '', tail] = address.split('::');
  const left = head ? head.split(':') : [];
  if (tail === undefined) return left;
  const right = tail ? tail.split(':') : [];
  const embeddedIpv4 = isIPv4(right.at(-1) ?? '');
  const width = left.length + right.length + Number(embeddedIpv4);
  return [...left, ...Array<string>(8 - width).fill('0'), ...right];
}

// One household or server holds a whole IPv6 /64, so every address in it counts as one network.
export function networkOf(address: string) {
  const bare = address.split('%')[0]!;
  const mapped = /^::ffff:(\d{1,3}(?:\.\d{1,3}){3})$/i.exec(bare);
  if (mapped) return mapped[1]!;
  if (!isIPv6(bare)) return bare;
  const prefix = ipv6Groups(bare).slice(0, 4).map(group => parseInt(group, 16).toString(16));
  return prefix.join(':') + '::/64';
}

function tooMany(message: string): never {
  throw new HttpException({ code: 'ANONYMOUS_START_LIMIT', message }, HttpStatus.TOO_MANY_REQUESTS);
}

// The audit takes its page limit as a number or as digits, so both count against a visitor's cap.
function requestedPages(value: unknown) {
  if (typeof value === 'number') return value;
  if (typeof value === 'string') return Number(value.trim());
  return 1;
}

function signUpFirst(message: string): never {
  throw new ForbiddenException({ code: 'ACCOUNT_REQUIRED', message });
}

// Moves everything an anonymous visitor made into the account they signed in to.
export async function claimWorkspace(db: Database, from: string, to: string) {
  if (from === to) return;
  await db.transaction(async tx => {
    await tx.update(projects).set({ tenant: to }).where(eq(projects.tenant, from));
    await tx.update(agencyReports).set({ ownerTenant: to }).where(eq(agencyReports.ownerTenant, from));
    await tx.update(agencySources).set({ approvedByTenant: to }).where(eq(agencySources.approvedByTenant, from));
    await tx.delete(monthlyUsage).where(eq(monthlyUsage.tenant, from));
    await tx.delete(providerConnections).where(eq(providerConnections.tenant, from));
  });
}

// Every table that holds project data, children before parents. The schema test fails when a new one is missing.
export const projectDataTables = [researchAlerts, alertJobs, alertRules, actions, watchlist, briefs, agencySources,
  agencyReports, savedViews, estimates, runs, schedules, submissionEvents, submissions, productProfiles,
  contentArticleClicks, contentArticleVersions, contentCmsPosts, contentCmsSyncs, contentDeliveries, contentPageRows,
  contentIndexChecks, contentIndexPings, contentRepositoryFiles, contentRepositorySyncs, contentToolJobs,
  contentWritingJobs, contentArticles, contentHeadlines, contentCmsConnections, contentWebhooks, contentPageSets,
  contentRepositories, contentSettings, contentSites, contentLinkPages, contentLinkRefreshes, outreachReplies,
  outreachThreads, mentionPitches, mentionProspects, outreachSettings, buyerQuestionSets, citedPageChecks,
  submissionCampaignTargets, submissionCampaigns, pressReleases, projectOwnership, projects];

// Articles, CMS connections, webhooks and page sets each have rows of their own, which go before them.
async function removeContentData(tx: Transaction, ids: string[]) {
  const articleIds = tx.select({ id: contentArticles.id }).from(contentArticles).where(inArray(contentArticles.projectId, ids));
  const connectionIds = tx.select({ id: contentCmsConnections.id }).from(contentCmsConnections)
    .where(inArray(contentCmsConnections.projectId, ids));
  const webhookIds = tx.select({ id: contentWebhooks.id }).from(contentWebhooks).where(inArray(contentWebhooks.projectId, ids));
  const setIds = tx.select({ id: contentPageSets.id }).from(contentPageSets).where(inArray(contentPageSets.projectId, ids));
  await tx.delete(contentArticleClicks).where(inArray(contentArticleClicks.articleId, articleIds));
  await tx.delete(contentArticleVersions).where(inArray(contentArticleVersions.articleId, articleIds));
  const postOfProject = or(inArray(contentCmsPosts.connectionId, connectionIds), inArray(contentCmsPosts.articleId, articleIds));
  await tx.delete(contentCmsPosts).where(postOfProject);
  const syncOfProject = or(inArray(contentCmsSyncs.connectionId, connectionIds), inArray(contentCmsSyncs.articleId, articleIds));
  await tx.delete(contentCmsSyncs).where(syncOfProject);
  const deliveryOfProject = or(inArray(contentDeliveries.webhookId, webhookIds),
    inArray(contentDeliveries.articleId, articleIds));
  await tx.delete(contentDeliveries).where(deliveryOfProject);
  await tx.delete(contentPageRows).where(inArray(contentPageRows.setId, setIds));
  await tx.delete(contentIndexChecks).where(inArray(contentIndexChecks.projectId, ids));
  await tx.delete(contentIndexPings).where(inArray(contentIndexPings.projectId, ids));
  await tx.delete(contentRepositoryFiles).where(inArray(contentRepositoryFiles.projectId, ids));
  await tx.delete(contentRepositorySyncs).where(inArray(contentRepositorySyncs.projectId, ids));
  await tx.delete(contentToolJobs).where(inArray(contentToolJobs.projectId, ids));
  await tx.delete(contentWritingJobs).where(inArray(contentWritingJobs.projectId, ids));
  await tx.delete(contentArticles).where(inArray(contentArticles.projectId, ids));
  await tx.delete(contentHeadlines).where(inArray(contentHeadlines.projectId, ids));
  await tx.delete(contentCmsConnections).where(inArray(contentCmsConnections.projectId, ids));
  await tx.delete(contentWebhooks).where(inArray(contentWebhooks.projectId, ids));
  await tx.delete(contentPageSets).where(inArray(contentPageSets.projectId, ids));
  await tx.delete(contentRepositories).where(inArray(contentRepositories.projectId, ids));
  await tx.delete(contentSettings).where(inArray(contentSettings.projectId, ids));
  await tx.delete(contentSites).where(inArray(contentSites.projectId, ids));
  await tx.delete(contentLinkPages).where(inArray(contentLinkPages.projectId, ids));
  await tx.delete(contentLinkRefreshes).where(inArray(contentLinkRefreshes.projectId, ids));
}

// A thread opens with a pitch and a later pitch may belong to a thread, so pitches let go of their threads first.
async function removeMentionData(tx: Transaction, ids: string[]) {
  await tx.update(mentionPitches).set({ threadId: null }).where(inArray(mentionPitches.projectId, ids));
  await tx.delete(outreachReplies).where(inArray(outreachReplies.projectId, ids));
  await tx.delete(outreachThreads).where(inArray(outreachThreads.projectId, ids));
  await tx.delete(mentionPitches).where(inArray(mentionPitches.projectId, ids));
  await tx.delete(mentionProspects).where(inArray(mentionProspects.projectId, ids));
  await tx.delete(outreachSettings).where(inArray(outreachSettings.projectId, ids));
}

export async function removeTenantData(tx: Transaction, tenant: string) {
  const owned = await tx.select({ id: projects.id }).from(projects).where(eq(projects.tenant, tenant));
  const ids = owned.map(row => row.id);
  if (ids.length) {
    const ruleIds = tx.select({ id: alertRules.id }).from(alertRules).where(inArray(alertRules.projectId, ids));
    const runIds = tx.select({ id: runs.id }).from(runs).where(inArray(runs.projectId, ids));
    const reportIds = tx.select({ id: agencyReports.id }).from(agencyReports).where(inArray(agencyReports.ownerProjectId, ids));
    const submissionIds = tx.select({ id: submissions.id }).from(submissions).where(inArray(submissions.projectId, ids));
    await tx.delete(researchAlerts).where(inArray(researchAlerts.projectId, ids));
    await tx.delete(alertJobs).where(or(inArray(alertJobs.ruleId, ruleIds), inArray(alertJobs.runId, runIds)));
    await tx.delete(alertRules).where(inArray(alertRules.projectId, ids));
    await tx.delete(actions).where(inArray(actions.projectId, ids));
    await tx.delete(watchlist).where(inArray(watchlist.projectId, ids));
    await tx.delete(briefs).where(inArray(briefs.projectId, ids));
    await tx.delete(agencySources).where(or(inArray(agencySources.projectId, ids), inArray(agencySources.reportId, reportIds)));
    await tx.delete(agencyReports).where(inArray(agencyReports.ownerProjectId, ids));
    await tx.delete(savedViews).where(inArray(savedViews.projectId, ids));
    await tx.delete(estimates).where(inArray(estimates.projectId, ids));
    await tx.delete(runs).where(inArray(runs.projectId, ids));
    await tx.delete(schedules).where(inArray(schedules.projectId, ids));
    await tx.delete(submissionEvents).where(inArray(submissionEvents.submissionId, submissionIds));
    await tx.delete(submissions).where(inArray(submissions.projectId, ids));
    await tx.delete(submissionCampaignTargets).where(inArray(submissionCampaignTargets.projectId, ids));
    await tx.delete(submissionCampaigns).where(inArray(submissionCampaigns.projectId, ids));
    await tx.delete(pressReleases).where(inArray(pressReleases.projectId, ids));
    await tx.delete(productProfiles).where(inArray(productProfiles.projectId, ids));
    await removeContentData(tx, ids);
    await removeMentionData(tx, ids);
    await tx.delete(buyerQuestionSets).where(inArray(buyerQuestionSets.projectId, ids));
    await tx.delete(citedPageChecks).where(inArray(citedPageChecks.projectId, ids));
    await tx.delete(projectOwnership).where(inArray(projectOwnership.projectId, ids));
    await tx.delete(projects).where(inArray(projects.id, ids));
  }
  await tx.delete(monthlyUsage).where(eq(monthlyUsage.tenant, tenant));
  await tx.delete(providerConnections).where(eq(providerConnections.tenant, tenant));
}

@Injectable()
export class AnonymousWorkspaces implements OnApplicationBootstrap, BeforeApplicationShutdown {
  private readonly logger = new Logger(AnonymousWorkspaces.name);
  private readonly key = createHash('sha256').update('pinler-anonymous-start:' + (process.env.PINLER_AUTH_SECRET ?? '')).digest();
  readonly enabled = Boolean(process.env.PINLER_AUTH_SECRET) && process.env.PINLER_ANONYMOUS_START !== 'false';
  readonly proofBits = integer('PINLER_ANONYMOUS_PROOF_BITS', 16, 1, 24);
  private readonly dailyLimit = integer('PINLER_ANONYMOUS_DAILY_LIMIT', 200, 0, 100000);
  private timer?: NodeJS.Timeout;
  private pending?: Promise<void>;

  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase) {}

  onApplicationBootstrap() {
    this.timer = setInterval(() => void this.sweep(), 60 * 60 * 1000);
    this.timer.unref();
    void this.sweep();
  }
  async beforeApplicationShutdown() {
    if (this.timer) clearInterval(this.timer);
    await this.pending;
  }

  private sign(value: string) { return createHmac('sha256', this.key).update(value).digest('base64url'); }

  challenge(now = Date.now()) {
    const body = 'v1.' + (now + challengeSeconds * 1000) + '.' + randomBytes(16).toString('hex');
    return { challenge: body + '.' + this.sign(body), bits: this.proofBits };
  }

  private verify(challenge: unknown, proof: unknown, now: number) {
    if (typeof challenge !== 'string' || typeof proof !== 'string' || !/^[0-9a-z]{1,32}$/.test(proof))
      throw new BadRequestException('Start again from the home page.');
    const match = /^(v1\.(\d{13})\.[0-9a-f]{32})\.([A-Za-z0-9_-]{43})$/.exec(challenge);
    const expected = match && Buffer.from(this.sign(match[1]!));
    if (!match || !expected || !timingSafeEqual(expected, Buffer.from(match[3]!)) || Number(match[2]) < now)
      throw new BadRequestException('This start link expired. Start again from the home page.');
    const digest = createHash('sha256').update(challenge + ':' + proof).digest();
    if (leadingZeroBits(digest) < this.proofBits) throw new BadRequestException('Start again from the home page.');
    return match[1]!;
  }

  clientKey(address: string) { return this.sign('address:' + networkOf(address)); }

  // Reserves a start before the user exists, so parallel requests cannot pass the limits together.
  async reserve(challenge: unknown, proof: unknown, address: string, now = Date.now()) {
    const nonce = this.verify(challenge, proof, now);
    const clientKey = this.clientKey(address);
    const hour = new Date(now - 60 * 60 * 1000);
    const day = new Date(now - 24 * 60 * 60 * 1000);
    return this.storage.db.transaction(async tx => {
      await tx.execute(sql`select pg_advisory_xact_lock(hashtext('ever-pinler-anonymous-start'))`);
      const [recent] = await tx.select({
        hour: sql<number>`count(*) filter (where ${anonymousWorkspaces.createdAt} > ${hour})`.mapWith(Number),
        day: count(),
      }).from(anonymousWorkspaces).where(and(eq(anonymousWorkspaces.clientKey, clientKey), gt(anonymousWorkspaces.createdAt, day)));
      if (recent!.hour >= perAddressHour || recent!.day >= perAddressDay)
        tooMany('Too many new workspaces from this network. Sign in, or try again later.');
      const [all] = await tx.select({ day: count() }).from(anonymousWorkspaces).where(gt(anonymousWorkspaces.createdAt, day));
      if (all!.day >= this.dailyLimit) tooMany('New workspaces are paused for today. Sign in, or try again tomorrow.');
      const [row] = await tx.insert(anonymousWorkspaces).values({ clientKey, challenge: nonce,
        expiresAt: new Date(now + anonymousLifetimeDays * 24 * 60 * 60 * 1000) })
        .onConflictDoNothing({ target: anonymousWorkspaces.challenge }).returning({ id: anonymousWorkspaces.id,
          expiresAt: anonymousWorkspaces.expiresAt });
      if (!row) throw new BadRequestException('This start link was already used. Start again from the home page.');
      return row;
    });
  }

  async activate(reservation: { id: string; expiresAt: Date }, userId: string, sessionToken: string) {
    await this.storage.db.transaction(async tx => {
      await tx.update(anonymousWorkspaces).set({ userId, tenant: personalTenant(userId) })
        .where(eq(anonymousWorkspaces.id, reservation.id));
      // The visitor comes back with the same browser until the workspace expires.
      await tx.update(authSession).set({ expiresAt: reservation.expiresAt })
        .where(and(eq(authSession.token, sessionToken), eq(authSession.userId, userId)));
    });
  }

  async discard(userId: string) {
    await this.storage.db.delete(authUser).where(and(eq(authUser.id, userId), eq(authUser.isAnonymous, true)));
  }

  async release(reservation: { id: string }) {
    await this.storage.db.delete(anonymousWorkspaces).where(and(eq(anonymousWorkspaces.id, reservation.id),
      isNull(anonymousWorkspaces.userId)));
  }

  private async anonymous(tenant: string) {
    if (!isPersonalTenant(tenant)) return false;
    const [user] = await this.storage.db.select({ anonymous: authUser.isAnonymous }).from(authUser)
      .where(eq(authUser.id, tenant.slice('user:'.length)));
    return user?.anonymous === true;
  }

  // One statement checks and counts, so requests sent together cannot all pass a cap.
  private async take(tenant: string, counter: 'projectsStarted' | 'runsStarted', cap: number) {
    const column = anonymousWorkspaces[counter];
    const change: PgUpdateSetSource<typeof anonymousWorkspaces> = { [counter]: sql`${column} + 1` };
    const [taken] = await this.storage.db.update(anonymousWorkspaces).set(change)
      .where(and(eq(anonymousWorkspaces.tenant, tenant), lt(column, cap))).returning({ id: anonymousWorkspaces.id });
    return taken !== undefined;
  }

  async assertProjectAllowed(tenant: string) {
    if (!(await this.anonymous(tenant))) return;
    if (!(await this.take(tenant, 'projectsStarted', anonymousQuota.projects)))
      signUpFirst('Sign up to create more than ' + anonymousQuota.projects + ' projects.');
  }

  async assertRunAllowed(tenant: string, input: Record<string, unknown>) {
    if (!(await this.anonymous(tenant))) return;
    if (requestedPages(input.maxPages) > anonymousQuota.auditPages)
      signUpFirst('Sign up to audit more than ' + anonymousQuota.auditPages + ' pages.');
    if (!(await this.take(tenant, 'runsStarted', anonymousQuota.runs)))
      signUpFirst('Sign up to start more than ' + anonymousQuota.runs + ' research runs.');
  }

  sweep() {
    if (!this.pending) {
      this.pending = this.removeExpired()
        .catch(() => this.logger.error('Expired anonymous workspaces could not be removed. They will be checked again.'))
        .finally(() => { this.pending = undefined; });
    }
    return this.pending;
  }

  private async removeExpired(now = new Date()) {
    const stale = new Date(now.getTime() - reservationMinutes * 60 * 1000);
    for (let batch = 0; batch < 20; batch++) {
      const expired = await this.storage.db.select().from(anonymousWorkspaces)
        .where(or(lt(anonymousWorkspaces.expiresAt, now), and(isNull(anonymousWorkspaces.userId),
          lt(anonymousWorkspaces.createdAt, stale)))).limit(25);
      for (const row of expired) {
        await this.storage.db.transaction(async tx => {
          if (row.tenant) await removeTenantData(tx, row.tenant);
          if (row.userId) await tx.delete(authUser).where(and(eq(authUser.id, row.userId), eq(authUser.isAnonymous, true)));
          await tx.delete(anonymousWorkspaces).where(eq(anonymousWorkspaces.id, row.id));
        });
      }
      if (expired.length < 25) break;
    }
    // A visitor whose start failed halfway has no reservation row. Remove it once it would have expired anyway.
    const orphans = await this.storage.db.select({ id: authUser.id }).from(authUser)
      .leftJoin(anonymousWorkspaces, eq(anonymousWorkspaces.userId, authUser.id))
      .where(and(eq(authUser.isAnonymous, true), isNull(anonymousWorkspaces.id),
        lt(authUser.createdAt, new Date(now.getTime() - anonymousLifetimeDays * 24 * 60 * 60 * 1000)))).limit(100);
    for (const orphan of orphans) {
      await this.storage.db.transaction(async tx => {
        await removeTenantData(tx, personalTenant(orphan.id));
        await tx.delete(authUser).where(and(eq(authUser.id, orphan.id), eq(authUser.isAnonymous, true)));
      });
    }
  }
}
