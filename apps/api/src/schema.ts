import { sql } from 'drizzle-orm';
import { boolean, date, foreignKey, index, integer, jsonb, pgTable, primaryKey, text, timestamp, unique, uniqueIndex, uuid, type AnyPgColumn }
  from 'drizzle-orm/pg-core';
import type { ResearchAlertTrigger } from '@ever-pinler/plugin-sdk';
import type { PreparedChange, Problem, RepositoryFacts } from '@ever-pinler/destinations';
import type { ArticleTool, ContactPoint } from '@ever-pinler/providers';
import type { PageField, PageValues } from './page-template.js';
import type { ConsentRegion, ContactsState, OutreachSender, PitchCheck, PitchKind, PitchOrigin, PitchSendRoute,
  PitchState, PitchWriteState } from './pitches.js';
import type { PressQuote, PressReleaseKind, PressReleaseState } from './press-releases.js';
import type { PitchPurpose, ReplyOrigin, ReplyRequest, ThreadState } from './outreach.js';
import type { ProspectReading, ProspectReason, ProspectState } from './prospects.js';
import type { RankingGoal } from './destinations.service.js';
export * from './auth-schema.js';

export interface Observation {
  kind: string;
  label: string;
  value: string | number | null;
  url?: string;
  details?: Record<string, unknown>;
}
export interface Recommendation {
  title: string;
  reason: string;
  evidence: number[];
  priority?: 'high' | 'medium' | 'low';
}
export interface ResearchCost {
  amount: number;
  currency: string;
}
export type RunStatus = 'queued' | 'running' | 'completed' | 'failed';
const clock = (name: string) => timestamp(name, { withTimezone: true, mode: 'date' });
const id = () => uuid('id').primaryKey().defaultRandom();
const created = () => clock('created_at').notNull().defaultNow();

export const projects = pgTable('projects', {
  id: id(),
  tenant: text('tenant').notNull(),
  name: text('name').notNull(),
  domain: text('domain').notNull(),
  market: text('market').notNull(),
  language: text('language').notNull(),
  createdAt: created(),
}, table => [index('projects_tenant_created_idx').on(table.tenant, table.createdAt, table.id)]);

export const savedViews = pgTable('saved_views', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  name: text('name').notNull(),
  report: text('report').$type<'answer-cohorts' | 'audit-history'>().notNull(),
  filters: jsonb('filters').$type<Record<string, string | number>>().notNull(),
  revision: integer('revision').notNull().default(1),
  requestKey: text('request_key'),
  requestHash: text('request_hash'),
  archivedAt: clock('archived_at'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [
  index('saved_views_project_updated_idx').on(table.projectId, table.updatedAt, table.id),
  unique('saved_views_project_request_key').on(table.projectId, table.requestKey),
]);

export const agencyReports = pgTable('agency_reports', {
  id: id(),
  ownerProjectId: uuid('owner_project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  ownerTenant: text('owner_tenant').notNull(),
  title: text('title').notNull(),
  inviteHash: text('invite_hash').unique(),
  inviteExpiresAt: clock('invite_expires_at'),
  shareHash: text('share_hash').unique(),
  shareExpiresAt: clock('share_expires_at'),
  shareSources: jsonb('share_sources').$type<string[]>().notNull().default([]),
  createdAt: created(),
}, table => [index('agency_reports_owner_idx').on(table.ownerProjectId, table.createdAt, table.id)]);

export const agencySources = pgTable('agency_sources', {
  reportId: uuid('report_id').notNull().references(() => agencyReports.id, { onDelete: 'restrict' }),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  approvalId: uuid('approval_id').notNull().defaultRandom().unique(),
  approvedByTenant: text('approved_by_tenant').notNull(),
  dataset: text('dataset').$type<'answer-citation-evidence'>().notNull(),
  label: text('label').notNull(),
  approvedAt: clock('approved_at').notNull().defaultNow(),
  revokedAt: clock('revoked_at'),
}, table => [primaryKey({ columns: [table.reportId, table.projectId] }),
  index('agency_sources_project_idx').on(table.projectId, table.approvedAt)]);

export const schedules = pgTable('schedules', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id),
  providerId: text('provider_id').notNull(),
  capability: text('capability').notNull(),
  input: jsonb('input').$type<Record<string, unknown>>().notNull(),
  intervalMinutes: integer('interval_minutes').notNull(),
  nextRunAt: clock('next_run_at').notNull(),
  enabled: boolean('enabled').notNull().default(true),
  createdAt: created(),
}, table => [index('schedules_due_idx').on(table.enabled, table.nextRunAt),
  index('schedules_project_created_idx').on(table.projectId, table.createdAt, table.id)]);

export const runs = pgTable('research_runs', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id),
  scheduleId: uuid('schedule_id').references(() => schedules.id),
  requestKey: text('request_key'),
  providerId: text('provider_id').notNull(),
  capability: text('capability').notNull(),
  input: jsonb('input').$type<Record<string, unknown>>().notNull(),
  // A series is bound to the actual input, collection plugin and project locale.
  series: text('series').notNull(),
  status: text('status').$type<RunStatus>().notNull().default('queued'),
  error: text('error'),
  observations: jsonb('observations').$type<Observation[]>().notNull().default([]),
  recommendations: jsonb('recommendations').$type<Recommendation[]>().notNull().default([]),
  cost: jsonb('cost').$type<ResearchCost>(),
  createdAt: created(),
  startedAt: clock('started_at'),
  completedAt: clock('completed_at'),
}, table => [unique('research_runs_project_request_key').on(table.projectId, table.requestKey),
  index('research_runs_ready_idx').on(table.status, table.createdAt, table.id),
  index('research_runs_project_created_idx').on(table.projectId, table.createdAt, table.id),
  index('research_runs_series_idx').on(table.projectId, table.series, table.completedAt)]);

export const briefs = pgTable('briefs', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id),
  runId: uuid('run_id').notNull().unique().references(() => runs.id),
  title: text('title').notNull(),
  createdAt: created(),
}, table => [index('briefs_project_created_idx').on(table.projectId, table.createdAt, table.id)]);

export const watchKinds = ['keyword', 'prompt', 'page', 'domain', 'custom'] as const;

export interface HistoricalCost {
  currency: string;
  samples: number;
  minimum: number;
  maximum: number;
  mean: number;
}
export const estimates = pgTable('estimates', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id),
  providerId: text('provider_id').notNull(),
  capability: text('capability').notNull(),
  series: text('series').notNull(),
  meteredRuns: integer('metered_runs').notNull(),
  plannedCalls: integer('planned_calls'),
  cost: jsonb('cost').$type<HistoricalCost>(),
  createdAt: created(),
}, table => [index('estimates_project_created_idx').on(table.projectId, table.createdAt, table.id)]);
export const priorities = ['high', 'medium', 'low'] as const;
export const actionStates = ['open', 'in_progress', 'implemented', 'verified', 'dismissed'] as const;

export const monthlyUsage = pgTable('monthly_usage', {
  tenant: text('tenant').notNull(),
  month: text('month').notNull(),
  meteredRuns: integer('metered_runs').notNull().default(0),
  additionalUnits: integer('additional_units').notNull().default(0),
}, table => [primaryKey({ columns: [table.tenant, table.month] })]);

export const providerConnections = pgTable('provider_connections', {
  tenant: text('tenant').notNull(),
  providerId: text('provider_id').notNull(),
  enabled: boolean('enabled').notNull().default(true),
  sealedCredentials: text('sealed_credentials'),
  configuredAt: clock('configured_at'),
  stateHash: text('state_hash'),
  sealedVerifier: text('sealed_verifier'),
  stateExpiresAt: clock('state_expires_at'),
}, table => [primaryKey({ columns: [table.tenant, table.providerId] })]);

export const watchlist = pgTable('watchlist', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id),
  name: text('name').notNull(),
  kind: text('kind').$type<typeof watchKinds[number]>().notNull(),
  providerId: text('provider_id').notNull(),
  capability: text('capability').notNull(),
  input: jsonb('input').$type<Record<string, unknown>>().notNull(),
  sourceRunId: uuid('source_run_id').references(() => runs.id),
  sourceObservation: integer('source_observation'),
  createdAt: created(),
}, table => [index('watchlist_project_created_idx').on(table.projectId, table.createdAt, table.id)]);

export const actions = pgTable('actions', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id),
  runId: uuid('run_id').notNull().references(() => runs.id),
  ordinal: integer('ordinal').notNull(),
  title: text('title').notNull(),
  reason: text('reason').notNull(),
  evidence: jsonb('evidence').$type<number[]>().notNull(),
  priority: text('priority').$type<typeof priorities[number]>().notNull().default('medium'),
  status: text('status').$type<typeof actionStates[number]>().notNull().default('open'),
  owner: text('owner'),
  externalRef: text('external_ref'),
  verificationRunId: uuid('verification_run_id').references(() => runs.id),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [unique('actions_run_ordinal').on(table.runId, table.ordinal),
  index('actions_project_status_idx').on(table.projectId, table.status, table.createdAt)]);

export const alertRules = pgTable('alert_rules', {
  id: id(), projectId: uuid('project_id').notNull().references(() => projects.id),
  trigger: text('trigger').$type<ResearchAlertTrigger>().notNull(), sinkId: text('sink_id').notNull(),
  enabled: boolean('enabled').notNull().default(true), createdAt: created(),
}, table => [unique('alert_rule_target').on(table.projectId, table.trigger, table.sinkId)]);

export const alertJobs = pgTable('alert_jobs', {
  ruleId: uuid('rule_id').notNull().references(() => alertRules.id),
  runId: uuid('run_id').notNull().references(() => runs.id),
  processed: boolean('processed').notNull().default(false), createdAt: created(),
}, table => [primaryKey({ columns: [table.ruleId, table.runId] }),
  index('alert_jobs_pending').on(table.processed, table.createdAt)]);

export type DeliveryState = 'queued' | 'delivering' | 'delivered' | 'failed' | 'suppressed';
export const researchAlerts = pgTable('research_alerts', {
  id: id(), projectId: uuid('project_id').notNull().references(() => projects.id),
  ruleId: uuid('rule_id').notNull().references(() => alertRules.id),
  runId: uuid('run_id').notNull().references(() => runs.id), baselineRunId: uuid('baseline_run_id').references(() => runs.id),
  trigger: text('trigger').$type<ResearchAlertTrigger>().notNull(), sinkId: text('sink_id').notNull(),
  previousPosition: integer('previous_position'), currentPosition: integer('current_position'),
  observedAt: clock('observed_at').notNull(), createdAt: created(), readAt: clock('read_at'),
  delivery: text('delivery').$type<DeliveryState>().notNull(), attempts: integer('attempts').notNull().default(0),
  availableAt: clock('available_at').defaultNow().notNull(), lease: uuid('lease'), deliveredAt: clock('delivered_at'),
}, table => [unique('research_alert_rule_run').on(table.ruleId, table.runId),
  index('research_alerts_project').on(table.projectId, table.createdAt, table.id),
  index('research_alerts_delivery').on(table.delivery, table.availableAt)]);

export const pricingModels = ['free', 'freemium', 'paid', 'open-source'] as const;
export const productProfiles = pgTable('product_profiles', {
  projectId: uuid('project_id').primaryKey().references(() => projects.id, { onDelete: 'restrict' }),
  revision: integer('revision').notNull().default(1),
  name: text('name').notNull(),
  kind: text('kind').notNull(),
  summary: text('summary').notNull(),
  description: text('description').notNull(),
  websiteUrl: text('website_url'),
  repositoryUrl: text('repository_url'),
  license: text('license'),
  pricing: text('pricing').$type<typeof pricingModels[number]>().notNull(),
  openSource: boolean('open_source').notNull(),
  categories: jsonb('categories').$type<string[]>().notNull().default([]),
  facts: jsonb('facts').$type<RepositoryFacts>(),
  factsReadAt: clock('facts_read_at'),
  // The read-only link to the submissions report: only a hash of its token is kept.
  reportShareHash: text('report_share_hash').unique(),
  reportShareExpiresAt: clock('report_share_expires_at'),
  // The public listing badge. Its id sits in README images, so it is stored as is.
  listingBadgeId: text('listing_badge_id').unique(),
  listingBadgeCreatedAt: clock('listing_badge_created_at'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
});

export const submissionStates = ['draft', 'approved', 'sending', 'uncertain', 'needs_you', 'sent', 'accepted', 'listed',
  'declined', 'failed', 'skipped', 'withdrawn', 'removed'] as const;
export type SubmissionState = typeof submissionStates[number];
// A destination holds at most one open submission per project; a closed one can be prepared again.
export const closedSubmissionStates = ['declined', 'failed', 'skipped', 'withdrawn', 'removed'] as const;
export const submissions = pgTable('submissions', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  destinationId: text('destination_id').notNull(),
  destinationRevision: integer('destination_revision').notNull(),
  profileRevision: integer('profile_revision').notNull(),
  state: text('state').$type<SubmissionState>().notNull().default('draft'),
  route: text('route').$type<'agent' | 'manual' | 'connection'>(),
  section: text('section'),
  entryOverride: text('entry_override'),
  change: jsonb('change').$type<PreparedChange>().notNull(),
  contentHash: text('content_hash').notNull(),
  problems: jsonb('problems').$type<Problem[]>().notNull().default([]),
  sections: jsonb('sections').$type<string[]>().notNull().default([]),
  requestKey: text('request_key'),
  approvedHash: text('approved_hash'),
  approvedAt: clock('approved_at'),
  receipt: jsonb('receipt').$type<{ kind: string; url: string; number?: number }>(),
  error: text('error'),
  lastCheckedAt: clock('last_checked_at'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [
  index('submissions_project_updated_idx').on(table.projectId, table.updatedAt, table.id),
  unique('submissions_project_request_key').on(table.projectId, table.requestKey),
  uniqueIndex('submissions_open_destination').on(table.projectId, table.destinationId)
    .where(sql`${table.state} not in ('declined', 'failed', 'skipped', 'withdrawn', 'removed')`),
]);

export const submissionEvents = pgTable('submission_events', {
  id: id(),
  submissionId: uuid('submission_id').notNull().references(() => submissions.id, { onDelete: 'restrict' }),
  kind: text('kind').notNull(),
  state: text('state').$type<SubmissionState>().notNull(),
  detail: jsonb('detail').$type<Record<string, unknown>>().notNull().default({}),
  createdAt: created(),
}, table => [index('submission_events_submission_idx').on(table.submissionId, table.createdAt, table.id)]);

export const contentPeriods = ['day', 'week', 'month'] as const;
export type ContentPeriod = typeof contentPeriods[number];
export const contentSettings = pgTable('content_settings', {
  projectId: uuid('project_id').primaryKey().references(() => projects.id, { onDelete: 'restrict' }),
  revision: integer('revision').notNull().default(1),
  audience: text('audience').notNull().default(''),
  cover: jsonb('cover').$type<string[]>().notNull().default([]),
  avoid: jsonb('avoid').$type<string[]>().notNull().default([]),
  excludedCompetitors: jsonb('excluded_competitors').$type<string[]>().notNull().default([]),
  language: text('language'),
  paceCount: integer('pace_count').notNull().default(0),
  pacePeriod: text('pace_period').$type<ContentPeriod>().notNull().default('week'),
  autopilot: boolean('autopilot').notNull().default(false),
  nofollowExternalLinks: boolean('nofollow_external_links').notNull().default(false),
  followedDomains: jsonb('followed_domains').$type<string[]>().notNull().default([]),
  // 0 reads the pages to link to only on request. Otherwise they are read again every so many days.
  linkRefreshDays: integer('link_refresh_days').notNull().default(0),
  linkRefreshDueAt: clock('link_refresh_due_at'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
});

export type OwnershipMethod = 'dns' | 'meta';

// Proof that the owner of the project's site set it up for this project. Each check replaces the last result.
export const projectOwnership = pgTable('project_ownership', {
  projectId: uuid('project_id').primaryKey().references(() => projects.id, { onDelete: 'restrict' }),
  token: text('token').notNull(),
  method: text('method').$type<OwnershipMethod>(),
  verifiedAt: clock('verified_at'),
  checkedAt: clock('checked_at'),
  problems: jsonb('problems').$type<string[]>().notNull().default([]),
  createdAt: created(),
});

export const headlineStates = ['suggested', 'scheduled', 'declined', 'writing', 'written'] as const;
export type HeadlineState = typeof headlineStates[number];
export interface HeadlineEvidence {
  runId: string;
  kind: string;
  keyword: string;
  volume: number | null;
  difficulty: number | null;
  intent: string | null;
  competitor?: string | null;
  position?: number | null;
  score?: number;
}
export const headlineSourceKinds = ['news', 'video'] as const;
export type HeadlineSourceKind = typeof headlineSourceKinds[number];
// The one story an article reports on. It comes from a finished research run, never from the person or agent.
export interface HeadlineSource {
  kind: HeadlineSourceKind;
  url: string;
  title: string;
  publisher: string | null;
  publishedAt: string | null;
  runId: string;
}
export const contentHeadlines = pgTable('content_headlines', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  headline: text('headline').notNull(),
  slug: text('slug').notNull(),
  // Lowercase words without punctuation or four-digit years, so "Best CRM 2025" and "best CRM 2026" collide.
  textKey: text('text_key').notNull(),
  brief: text('brief'),
  keyword: text('keyword'),
  origin: text('origin').$type<'suggested' | 'added'>().notNull(),
  evidence: jsonb('evidence').$type<HeadlineEvidence>(),
  source: jsonb('source').$type<HeadlineSource>(),
  state: text('state').$type<HeadlineState>().notNull(),
  prioritized: boolean('prioritized').notNull().default(false),
  scheduledAt: clock('scheduled_at'),
  decidedAt: clock('decided_at'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [
  index('content_headlines_project_state_idx').on(table.projectId, table.state, table.createdAt, table.id),
  uniqueIndex('content_headlines_open_slug').on(table.projectId, table.slug).where(sql`${table.state} <> 'declined'`),
  uniqueIndex('content_headlines_open_text').on(table.projectId, table.textKey).where(sql`${table.state} <> 'declined'`),
  uniqueIndex('content_headlines_open_source').on(table.projectId, sql`(${table.source}->>'url')`)
    .where(sql`${table.state} <> 'declined' and ${table.source} is not null`),
]);

export const articleStates = ['draft', 'approved'] as const;
export type ArticleState = typeof articleStates[number];
export const articleOrigins = ['agent', 'manual', 'pinler', 'template'] as const;
export type ArticleOrigin = typeof articleOrigins[number];
export interface ArticleCheck {
  code: string;
  severity: 'blocking' | 'warning';
  message: string;
}
// An openly licensed image shown at the top of an article, with what its licence asks the site to show.
export interface ArticleCover {
  source: 'commons';
  url: string;
  width: number;
  height: number;
  alt: string;
  page: string;
  title: string;
  license: string;
  licenseUrl: string | null;
  creator: string | null;
  attributionRequired: boolean;
  credit: string;
}

export const contentArticles = pgTable('content_articles', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  headlineId: uuid('headline_id').notNull().references(() => contentHeadlines.id, { onDelete: 'restrict' }),
  title: text('title').notNull(),
  slug: text('slug').notNull(),
  metaDescription: text('meta_description').notNull(),
  markdown: text('markdown').notNull(),
  sources: jsonb('sources').$type<string[]>().notNull().default([]),
  cover: jsonb('cover').$type<ArticleCover>(),
  // A mini-tool the published page shows in a sandboxed frame.
  tool: jsonb('tool').$type<ArticleTool>(),
  language: text('language').notNull(),
  checks: jsonb('checks').$type<ArticleCheck[]>().notNull().default([]),
  state: text('state').$type<ArticleState>().notNull().default('draft'),
  origin: text('origin').$type<ArticleOrigin>().notNull(),
  revision: integer('revision').notNull().default(1),
  contentHash: text('content_hash').notNull(),
  approvedHash: text('approved_hash'),
  approvedAt: clock('approved_at'),
  // The revision sites read. Later edits stay unpublished until someone publishes again.
  publishedRevision: integer('published_revision'),
  publishedAt: clock('published_at'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [
  unique('content_articles_headline').on(table.headlineId),
  unique('content_articles_project_slug').on(table.projectId, table.slug),
  index('content_articles_project_updated_idx').on(table.projectId, table.updatedAt, table.id),
  index('content_articles_project_published_idx').on(table.projectId, table.publishedAt, table.id),
]);

export const contentArticleVersions = pgTable('content_article_versions', {
  id: id(),
  articleId: uuid('article_id').notNull().references(() => contentArticles.id, { onDelete: 'restrict' }),
  revision: integer('revision').notNull(),
  title: text('title').notNull(),
  slug: text('slug').notNull(),
  metaDescription: text('meta_description').notNull(),
  markdown: text('markdown').notNull(),
  sources: jsonb('sources').$type<string[]>().notNull().default([]),
  cover: jsonb('cover').$type<ArticleCover>(),
  tool: jsonb('tool').$type<ArticleTool>(),
  origin: text('origin').$type<ArticleOrigin>().notNull(),
  contentHash: text('content_hash').notNull(),
  createdAt: created(),
}, table => [unique('content_article_versions_revision').on(table.articleId, table.revision)]);

// One page template and the rows of values it makes pages from. Each page is an ordinary article.
export const contentPageSets = pgTable('content_page_sets', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  name: text('name').notNull(),
  fields: jsonb('fields').$type<PageField[]>().notNull(),
  headlineTemplate: text('headline_template').notNull(),
  metaTemplate: text('meta_template').notNull(),
  bodyTemplate: text('body_template').notNull(),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [
  unique('content_page_sets_project_name').on(table.projectId, table.name),
  index('content_page_sets_project_idx').on(table.projectId, table.createdAt, table.id),
]);

export const contentPageRows = pgTable('content_page_rows', {
  id: id(),
  setId: uuid('set_id').notNull().references(() => contentPageSets.id, { onDelete: 'cascade' }),
  // Rows keep the order they were added in, so pages follow the order of the pasted table.
  position: integer('position').notNull(),
  values: jsonb('values').$type<PageValues>().notNull(),
  // The article made from this row. Rows without one are made on the next request.
  articleId: uuid('article_id').references(() => contentArticles.id, { onDelete: 'set null' }),
  createdAt: created(),
}, table => [
  index('content_page_rows_set_idx').on(table.setId, table.position, table.id),
]);

export const writingJobStates = ['queued', 'running', 'done', 'failed'] as const;
export type WritingJobState = typeof writingJobStates[number];

// Pinler writes a headline's article with the model a workspace connected. One job per headline, reused on retry.
export const contentWritingJobs = pgTable('content_writing_jobs', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  headlineId: uuid('headline_id').notNull().references(() => contentHeadlines.id, { onDelete: 'restrict' }),
  writerId: text('writer_id').notNull(),
  state: text('state').$type<WritingJobState>().notNull().default('queued'),
  error: text('error'),
  articleId: uuid('article_id').references(() => contentArticles.id, { onDelete: 'restrict' }),
  model: text('model'),
  inputTokens: integer('input_tokens'),
  outputTokens: integer('output_tokens'),
  requestedAt: clock('requested_at').notNull().defaultNow(),
  startedAt: clock('started_at'),
  finishedAt: clock('finished_at'),
}, table => [
  unique('content_writing_jobs_headline').on(table.headlineId),
  index('content_writing_jobs_state_idx').on(table.state, table.requestedAt),
]);

// Pinler writes an article's mini-tool from a description. One job per article, reused when asked again.
export const contentToolJobs = pgTable('content_tool_jobs', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  articleId: uuid('article_id').notNull().references(() => contentArticles.id, { onDelete: 'restrict' }),
  writerId: text('writer_id').notNull(),
  description: text('description').notNull(),
  // The frame height asked for. Without one, the model chooses it.
  height: integer('height'),
  // The article revision read when the tool was asked for. Someone changing the tool after it stops the job.
  revision: integer('revision').notNull(),
  state: text('state').$type<WritingJobState>().notNull().default('queued'),
  error: text('error'),
  // The checks that kept the written tool off the article.
  checks: jsonb('checks').$type<ArticleCheck[]>().notNull().default([]),
  savedRevision: integer('saved_revision'),
  model: text('model'),
  inputTokens: integer('input_tokens'),
  outputTokens: integer('output_tokens'),
  requestedAt: clock('requested_at').notNull().defaultNow(),
  startedAt: clock('started_at'),
  finishedAt: clock('finished_at'),
}, table => [
  unique('content_tool_jobs_article').on(table.articleId),
  index('content_tool_jobs_state_idx').on(table.state, table.requestedAt),
]);

// A site that hears when an article is published or taken down. The signing secret is sealed.
export const contentWebhooks = pgTable('content_webhooks', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  url: text('url').notNull(),
  secret: text('secret').notNull(),
  enabled: boolean('enabled').notNull().default(true),
  removedAt: clock('removed_at'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [index('content_webhooks_project_idx').on(table.projectId, table.createdAt, table.id)]);

export const contentEvents = ['article.published', 'article.unpublished'] as const;
export type ContentEvent = typeof contentEvents[number];
export const webhookDeliveryStates = ['queued', 'sending', 'delivered', 'failed'] as const;
export type WebhookDeliveryState = typeof webhookDeliveryStates[number];
export const contentDeliveries = pgTable('content_deliveries', {
  id: id(),
  webhookId: uuid('webhook_id').notNull().references(() => contentWebhooks.id, { onDelete: 'restrict' }),
  articleId: uuid('article_id').notNull().references(() => contentArticles.id, { onDelete: 'restrict' }),
  event: text('event').$type<ContentEvent>().notNull(),
  revision: integer('revision'),
  state: text('state').$type<WebhookDeliveryState>().notNull().default('queued'),
  attempts: integer('attempts').notNull().default(0),
  availableAt: clock('available_at').notNull().defaultNow(),
  lease: uuid('lease'),
  responseStatus: integer('response_status'),
  error: text('error'),
  deliveredAt: clock('delivered_at'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [
  index('content_deliveries_state_idx').on(table.state, table.availableAt),
  index('content_deliveries_webhook_idx').on(table.webhookId, table.createdAt, table.id),
]);

// Where the project's site shows each article, and whether search engines hear about changes through IndexNow.
export const contentSites = pgTable('content_sites', {
  projectId: uuid('project_id').primaryKey().references(() => projects.id, { onDelete: 'restrict' }),
  articleAddress: text('article_address'),
  indexNow: boolean('index_now').notNull().default(false),
  indexNowKey: text('index_now_key'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
});

export const indexPingStates = ['queued', 'sending', 'sent', 'failed'] as const;
export type IndexPingState = typeof indexPingStates[number];
export const contentIndexPings = pgTable('content_index_pings', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  articleId: uuid('article_id').notNull().references(() => contentArticles.id, { onDelete: 'restrict' }),
  event: text('event').$type<ContentEvent>().notNull(),
  url: text('url').notNull(),
  state: text('state').$type<IndexPingState>().notNull().default('queued'),
  attempts: integer('attempts').notNull().default(0),
  availableAt: clock('available_at').notNull().defaultNow(),
  lease: uuid('lease'),
  responseStatus: integer('response_status'),
  error: text('error'),
  sentAt: clock('sent_at'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [
  index('content_index_pings_state_idx').on(table.state, table.availableAt),
  index('content_index_pings_project_idx').on(table.projectId, table.createdAt, table.id),
]);

// Whether Google indexed an article at its address, asked of Search Console a few times after it goes live.
export const indexCheckStates = ['waiting', 'checking', 'indexed', 'not_indexed', 'failed', 'stopped'] as const;
export type IndexCheckState = typeof indexCheckStates[number];
export const contentIndexChecks = pgTable('content_index_checks', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  articleId: uuid('article_id').notNull().references(() => contentArticles.id, { onDelete: 'restrict' }),
  url: text('url').notNull(),
  state: text('state').$type<IndexCheckState>().notNull().default('waiting'),
  // The scheduled checks count from here: when the article went live at this address.
  startedAt: clock('started_at').notNull().defaultNow(),
  checks: integer('checks').notNull().default(0),
  attempts: integer('attempts').notNull().default(0),
  availableAt: clock('available_at').notNull().defaultNow(),
  lease: uuid('lease'),
  verdict: text('verdict'),
  coverage: text('coverage'),
  lastCrawlAt: clock('last_crawl_at'),
  reportUrl: text('report_url'),
  error: text('error'),
  checkedAt: clock('checked_at'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [
  uniqueIndex('content_index_checks_article_url').on(table.articleId, table.url),
  index('content_index_checks_state_idx').on(table.state, table.availableAt),
  index('content_index_checks_project_idx').on(table.projectId, table.createdAt, table.id),
]);

// Pages of the project's own site that articles can link to: read from its sitemaps or Search Console, or added
// by hand. Published articles join them without a row.
export const linkPageSources = ['sitemap', 'search-console', 'manual'] as const;
export type LinkPageSource = typeof linkPageSources[number];
export const contentLinkPages = pgTable('content_link_pages', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  url: text('url').notNull(),
  title: text('title'),
  source: text('source').$type<LinkPageSource>().notNull(),
  clicks: integer('clicks'),
  impressions: integer('impressions'),
  excluded: boolean('excluded').notNull().default(false),
  seenAt: clock('seen_at').notNull().defaultNow(),
  // Set when a complete read of the sitemaps no longer listed a page first found there. Cleared when it is back.
  missingSince: clock('missing_since'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [
  uniqueIndex('content_link_pages_project_url').on(table.projectId, table.url),
]);

export const linkRefreshTriggers = ['manual', 'scheduled'] as const;
export type LinkRefreshTrigger = typeof linkRefreshTriggers[number];
// One read of a project's sitemaps and Search Console, and what it changed in the pages to link to.
export const contentLinkRefreshes = pgTable('content_link_refreshes', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  trigger: text('trigger').$type<LinkRefreshTrigger>().notNull(),
  sitemapPages: integer('sitemap_pages').notNull(),
  searchPages: integer('search_pages').notNull(),
  added: integer('added').notNull(),
  missing: integer('missing').notNull(),
  returned: integer('returned').notNull(),
  notes: jsonb('notes').$type<string[]>().notNull().default([]),
  createdAt: created(),
}, table => [
  index('content_link_refreshes_project_idx').on(table.projectId, table.createdAt, table.id),
]);

// What Search Console reported for a published article's address over the last four weeks and the four before.
export const contentArticleClicks = pgTable('content_article_clicks', {
  articleId: uuid('article_id').primaryKey().references(() => contentArticles.id, { onDelete: 'restrict' }),
  url: text('url').notNull(),
  clicks: integer('clicks').notNull(),
  impressions: integer('impressions').notNull(),
  previousClicks: integer('previous_clicks').notNull(),
  previousImpressions: integer('previous_impressions').notNull(),
  readAt: clock('read_at').notNull(),
});

// The GitHub repository a project's site builds its articles from. Each change reaches it as a pull request.
export const articleExtensions = ['md', 'mdx'] as const;
export type ArticleExtension = typeof articleExtensions[number];
export const contentRepositories = pgTable('content_repositories', {
  projectId: uuid('project_id').primaryKey().references(() => projects.id, { onDelete: 'restrict' }),
  repository: text('repository').notNull(),
  branch: text('branch'),
  folder: text('folder').notNull().default(''),
  extension: text('extension').$type<ArticleExtension>().notNull().default('md'),
  enabled: boolean('enabled').notNull().default(true),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
});

export const repositorySyncStates = ['queued', 'sending', 'opened', 'unchanged', 'failed'] as const;
export type RepositorySyncState = typeof repositorySyncStates[number];
export const contentRepositorySyncs = pgTable('content_repository_syncs', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  articleId: uuid('article_id').notNull().references(() => contentArticles.id, { onDelete: 'restrict' }),
  event: text('event').$type<ContentEvent>().notNull(),
  revision: integer('revision'),
  repository: text('repository').notNull(),
  path: text('path').notNull(),
  previousPath: text('previous_path'),
  branch: text('branch'),
  pullRequestNumber: integer('pull_request_number'),
  pullRequestUrl: text('pull_request_url'),
  state: text('state').$type<RepositorySyncState>().notNull().default('queued'),
  attempts: integer('attempts').notNull().default(0),
  availableAt: clock('available_at').notNull().defaultNow(),
  lease: uuid('lease'),
  error: text('error'),
  sentAt: clock('sent_at'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [
  index('content_repository_syncs_state_idx').on(table.state, table.availableAt),
  index('content_repository_syncs_project_idx').on(table.projectId, table.createdAt, table.id),
]);

// Every version of an article file Pinler wrote to a repository, saved as soon as GitHub took it. A file whose blob is
// not listed here was written by someone else, and Pinler leaves it alone.
export const contentRepositoryFiles = pgTable('content_repository_files', {
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  articleId: uuid('article_id').notNull().references(() => contentArticles.id, { onDelete: 'restrict' }),
  repository: text('repository').notNull(),
  path: text('path').notNull(),
  sha: text('sha').notNull(),
  createdAt: created(),
}, table => [
  primaryKey({ columns: [table.projectId, table.repository, table.path, table.sha] }),
  index('content_repository_files_article_idx').on(table.articleId, table.repository),
]);

// The WordPress and Ghost sites a project publishes its articles to. Their credentials stay sealed.
export const cmsConnectionKinds = ['wordpress', 'ghost'] as const;
export type CmsConnectionKind = typeof cmsConnectionKinds[number];
export const cmsPublishModes = ['publish', 'draft'] as const;
export type CmsPublishMode = typeof cmsPublishModes[number];
export const contentCmsConnections = pgTable('content_cms_connections', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  kind: text('kind').$type<CmsConnectionKind>().notNull(),
  siteUrl: text('site_url').notNull(),
  login: text('login'),
  credentials: text('credentials').notNull(),
  publishAs: text('publish_as').$type<CmsPublishMode>().notNull().default('publish'),
  enabled: boolean('enabled').notNull().default(true),
  removedAt: clock('removed_at'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [
  index('content_cms_connections_project_idx').on(table.projectId, table.createdAt, table.id),
]);

// The post each article became on a connected site. It stays when the credentials are replaced, so the article keeps
// updating the same post.
export const contentCmsPosts = pgTable('content_cms_posts', {
  connectionId: uuid('connection_id').notNull().references(() => contentCmsConnections.id, { onDelete: 'restrict' }),
  articleId: uuid('article_id').notNull().references(() => contentArticles.id, { onDelete: 'restrict' }),
  // Null while Pinler creates the post, so a post the site made without answering in time is found again by its slug.
  remoteId: text('remote_id'),
  remoteUrl: text('remote_url'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [primaryKey({ columns: [table.connectionId, table.articleId] })]);

export const cmsSyncStates = ['queued', 'sending', 'sent', 'unchanged', 'failed'] as const;
export type CmsSyncState = typeof cmsSyncStates[number];
export const contentCmsSyncs = pgTable('content_cms_syncs', {
  id: id(),
  connectionId: uuid('connection_id').notNull().references(() => contentCmsConnections.id, { onDelete: 'restrict' }),
  articleId: uuid('article_id').notNull().references(() => contentArticles.id, { onDelete: 'restrict' }),
  event: text('event').$type<ContentEvent>().notNull(),
  revision: integer('revision'),
  state: text('state').$type<CmsSyncState>().notNull().default('queued'),
  attempts: integer('attempts').notNull().default(0),
  availableAt: clock('available_at').notNull().defaultNow(),
  lease: uuid('lease'),
  error: text('error'),
  remoteId: text('remote_id'),
  remoteUrl: text('remote_url'),
  sentAt: clock('sent_at'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [
  index('content_cms_syncs_state_idx').on(table.state, table.availableAt),
  index('content_cms_syncs_connection_idx').on(table.connectionId, table.createdAt, table.id),
]);

export const campaignPaces = ['day', 'week'] as const;
export type CampaignPace = typeof campaignPaces[number];
// One campaign per product: the goal ranks the destinations and the pace caps how many entries come due.
export const submissionCampaigns = pgTable('submission_campaigns', {
  projectId: uuid('project_id').primaryKey().references(() => projects.id, { onDelete: 'restrict' }),
  goal: text('goal').$type<RankingGoal>().notNull().default('fit'),
  size: integer('size').notNull().default(25),
  paceCount: integer('pace_count').notNull(),
  pacePer: text('pace_per').$type<CampaignPace>().notNull(),
  paused: boolean('paused').notNull().default(false),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
});

export const campaignTargetStates = ['proposed', 'approved', 'dropped'] as const;
export type CampaignTargetState = typeof campaignTargetStates[number];
export const submissionCampaignTargets = pgTable('submission_campaign_targets', {
  projectId: uuid('project_id').notNull(),
  destinationId: text('destination_id').notNull(),
  state: text('state').$type<CampaignTargetState>().notNull().default('proposed'),
  position: integer('position').notNull(),
  decidedAt: clock('decided_at'),
  createdAt: created(),
}, table => [
  primaryKey({ columns: [table.projectId, table.destinationId] }),
  foreignKey({ name: 'submission_campaign_targets_campaign_fk', columns: [table.projectId],
    foreignColumns: [submissionCampaigns.projectId] }).onDelete('restrict'),
  index('submission_campaign_targets_order_idx').on(table.projectId, table.position, table.destinationId),
]);

// One announcement of the project. The approval covers the exact text through its hash, and a change drops it.
export const pressReleases = pgTable('press_releases', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  state: text('state').$type<PressReleaseState>().notNull().default('draft'),
  kind: text('kind').$type<PressReleaseKind>().notNull(),
  headline: text('headline').notNull().default(''),
  subheading: text('subheading'),
  city: text('city').notNull().default(''),
  releaseDate: date('release_date', { mode: 'string' }),
  body: text('body').notNull().default(''),
  quotes: jsonb('quotes').$type<PressQuote[]>().notNull().default([]),
  evidence: jsonb('evidence').$type<string[]>().notNull().default([]),
  about: text('about').notNull().default(''),
  contactName: text('contact_name').notNull().default(''),
  contactEmail: text('contact_email'),
  contentHash: text('content_hash').notNull(),
  approvedHash: text('approved_hash'),
  approvedAt: clock('approved_at'),
  revision: integer('revision').notNull().default(1),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [index('press_releases_project_state_idx').on(table.projectId, table.state, table.updatedAt)]);

// The questions a buyer would ask an answer engine without naming the product, and the competitors the answers are
// read against. One list per project, saved whole with a revision so two editors never overwrite each other.
export const buyerQuestionSets = pgTable('buyer_question_sets', {
  projectId: uuid('project_id').primaryKey().references(() => projects.id, { onDelete: 'restrict' }),
  revision: integer('revision').notNull().default(1),
  questions: jsonb('questions').$type<string[]>().notNull().default([]),
  competitors: jsonb('competitors').$type<string[]>().notNull().default([]),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
});

export const citedPageStates = ['found', 'gone', 'unreadable'] as const;
// The latest reading of a page that answers cited, keyed by a hash of its address.
export const citedPageChecks = pgTable('cited_page_checks', {
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  pageId: text('page_id').notNull(),
  url: text('url').notNull(),
  state: text('state').$type<typeof citedPageStates[number]>().notNull(),
  linksProduct: boolean('links_product').notNull(),
  mentionsProduct: boolean('mentions_product').notNull(),
  competitorsLinked: jsonb('competitors_linked').$type<string[]>().notNull().default([]),
  competitorsMentioned: jsonb('competitors_mentioned').$type<string[]>().notNull().default([]),
  checkedAt: clock('checked_at').notNull().defaultNow(),
}, table => [primaryKey({ columns: [table.projectId, table.pageId] })]);

// A page or a whole site worth asking for a mention, one row per address, with every reason it was found for.
export const mentionProspects = pgTable('mention_prospects', {
  id: uuid('id').primaryKey().defaultRandom(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  address: text('address').notNull(),
  host: text('host').notNull(),
  title: text('title'),
  state: text('state').$type<ProspectState>().notNull().default('open'),
  skipReason: text('skip_reason'),
  reasons: jsonb('reasons').$type<ProspectReason[]>().notNull().default([]),
  reading: jsonb('reading').$type<ProspectReading>(),
  // The ways to reach whoever runs the page, as the page and its site's contact page show them.
  contacts: jsonb('contacts').$type<ContactPoint[]>(),
  contactsState: text('contacts_state').$type<ContactsState>(),
  contactsCheckedAt: clock('contacts_checked_at'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [
  uniqueIndex('mention_prospects_project_address_idx').on(table.projectId, table.address),
  index('mention_prospects_project_state_idx').on(table.projectId, table.state, table.updatedAt),
]);

// Which prospects a project wants: reasons to leave out, languages to keep and sites never to approach.
export const outreachSettings = pgTable('outreach_settings', {
  projectId: uuid('project_id').primaryKey().references(() => projects.id, { onDelete: 'restrict' }),
  revision: integer('revision').notNull().default(1),
  skipReasons: jsonb('skip_reasons').$type<string[]>().notNull().default([]),
  languages: jsonb('languages').$type<string[]>().notNull().default([]),
  blockedDomains: jsonb('blocked_domains').$type<string[]>().notNull().default([]),
  // Who pitches are from; it makes the footer of every pitch.
  sender: jsonb('sender').$type<OutreachSender>(),
  // How many days without an answer before a follow-up is due, and how many follow-ups a thread gets at most.
  followUpDays: integer('follow_up_days').notNull().default(5),
  followUpLimit: integer('follow_up_limit').notNull().default(2),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
});

// A request to the people behind a prospect to mention the product. Pinler checks and hands it over; the person sends
// it. A prospect holds at most one open pitch.
export const mentionPitches = pgTable('mention_pitches', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  prospectId: uuid('prospect_id').notNull().references(() => mentionProspects.id, { onDelete: 'restrict' }),
  kind: text('kind').$type<PitchKind>().notNull(),
  state: text('state').$type<PitchState>().notNull().default('draft'),
  recipient: text('recipient'),
  recipientName: text('recipient_name'),
  targetUrl: text('target_url').notNull(),
  subject: text('subject').notNull().default(''),
  body: text('body').notNull().default(''),
  footer: text('footer').notNull().default(''),
  // The page as read when the pitch was prepared, so quotes are checked against what the editor sees.
  pageText: text('page_text'),
  consentRegion: text('consent_region').$type<ConsentRegion>(),
  checks: jsonb('checks').$type<PitchCheck[]>().notNull().default([]),
  contentHash: text('content_hash').notNull(),
  approvedHash: text('approved_hash'),
  approvedAt: clock('approved_at'),
  revision: integer('revision').notNull().default(1),
  origin: text('origin').$type<PitchOrigin>().notNull(),
  writerId: text('writer_id'),
  writeState: text('write_state').$type<PitchWriteState>(),
  writeError: text('write_error'),
  writeModel: text('write_model'),
  writeInputTokens: integer('write_input_tokens'),
  writeOutputTokens: integer('write_output_tokens'),
  writeRequestedAt: clock('write_requested_at'),
  writeStartedAt: clock('write_started_at'),
  writeFinishedAt: clock('write_finished_at'),
  sentAt: clock('sent_at'),
  sentVia: text('sent_via').$type<PitchSendRoute>(),
  sentNote: text('sent_note'),
  skipReason: text('skip_reason'),
  // Follow-ups and answers belong to the thread their first pitch opened; a first pitch gets it once sent.
  threadId: uuid('thread_id').references((): AnyPgColumn => outreachThreads.id, { onDelete: 'restrict' }),
  purpose: text('purpose').$type<PitchPurpose>().notNull().default('pitch'),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [
  uniqueIndex('mention_pitches_open_prospect_idx').on(table.prospectId)
    .where(sql`${table.state} in ('draft', 'approved')`),
  index('mention_pitches_project_state_idx').on(table.projectId, table.state, table.updatedAt),
  index('mention_pitches_write_queue_idx').on(table.writeState, table.writeRequestedAt),
  index('mention_pitches_thread_idx').on(table.threadId),
]);

// The conversation a sent pitch opened with the people behind a prospect: who wrote last, what they asked for, and
// how many follow-ups went out. Pinler reads no mailbox; the person pastes the replies.
export const outreachThreads = pgTable('outreach_threads', {
  id: id(),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  prospectId: uuid('prospect_id').notNull().references(() => mentionProspects.id, { onDelete: 'restrict' }),
  openingPitchId: uuid('opening_pitch_id').notNull()
    .references((): AnyPgColumn => mentionPitches.id, { onDelete: 'restrict' }),
  recipient: text('recipient'),
  recipientName: text('recipient_name'),
  state: text('state').$type<ThreadState>().notNull().default('sent'),
  // What the latest reply asks for that only the person can decide.
  reasons: jsonb('reasons').$type<ReplyRequest[]>().notNull().default([]),
  followUpsSent: integer('follow_ups_sent').notNull().default(0),
  lastOutgoingAt: clock('last_outgoing_at'),
  lastIncomingAt: clock('last_incoming_at'),
  note: text('note'),
  // The page that carries the mention once the other side agreed, recorded by the person or an agent.
  placementUrl: text('placement_url'),
  placementCheckedAt: clock('placement_checked_at'),
  // Why the last read of the placement page did not confirm the mention.
  placementProblem: text('placement_problem'),
  revision: integer('revision').notNull().default(1),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [
  uniqueIndex('outreach_threads_opening_pitch_idx').on(table.openingPitchId),
  index('outreach_threads_project_state_idx').on(table.projectId, table.state, table.updatedAt),
  index('outreach_threads_prospect_idx').on(table.prospectId),
]);

// A reply the person or an agent pasted into a thread. Its text stays here only, and deleting the row removes it.
export const outreachReplies = pgTable('outreach_replies', {
  id: id(),
  threadId: uuid('thread_id').notNull().references(() => outreachThreads.id, { onDelete: 'restrict' }),
  projectId: uuid('project_id').notNull().references(() => projects.id, { onDelete: 'restrict' }),
  text: text('text').notNull(),
  receivedAt: clock('received_at').notNull(),
  origin: text('origin').$type<ReplyOrigin>().notNull(),
  requests: jsonb('requests').$type<ReplyRequest[]>().notNull().default([]),
  createdAt: created(),
  updatedAt: clock('updated_at').notNull().defaultNow(),
}, table => [
  index('outreach_replies_thread_idx').on(table.threadId, table.receivedAt),
]);
