import type { ArticleTool, ToolWritingJob } from './article-tools';
import type { ArticleCover } from './covers';

export const contentPeriods = [['day', 'Day'], ['week', 'Week'], ['month', 'Month']] as const;
export type ContentPeriod = typeof contentPeriods[number][0];
export type HeadlineState = 'suggested' | 'scheduled' | 'declined' | 'writing' | 'written';

export interface ContentSettings {
  projectId: string;
  revision: number;
  audience: string;
  cover: string[];
  avoid: string[];
  excludedCompetitors: string[];
  language: string | null;
  paceCount: number;
  pacePeriod: ContentPeriod;
  autopilot: boolean;
  nofollowExternalLinks: boolean;
  followedDomains: string[];
  linkRefreshDays: number;
  linkRefreshDueAt: string | null;
}
export interface HeadlineEvidence {
  runId: string;
  kind: string;
  keyword: string;
  volume: number | null;
  difficulty: number | null;
  intent: string | null;
  competitor?: string | null;
  position?: number | null;
}
// The news story an article reports on, as the news search found it.
export interface HeadlineSource {
  kind: 'news' | 'video';
  url: string;
  title: string;
  publisher: string | null;
  publishedAt: string | null;
  runId: string;
}
export interface ContentHeadline {
  id: string;
  headline: string;
  slug: string;
  brief: string | null;
  keyword: string | null;
  origin: 'suggested' | 'added';
  evidence: HeadlineEvidence | null;
  source: HeadlineSource | null;
  state: HeadlineState;
  prioritized: boolean;
  scheduledAt: string | null;
  updatedAt: string;
}

export function reportsOn(source: Pick<HeadlineSource, 'publisher'> & Partial<Pick<HeadlineSource, 'kind'>>) {
  const fromVideo = source.kind === 'video';
  if (fromVideo && source.publisher) return 'Written from a video by ' + source.publisher;
  if (fromVideo) return 'Written from a video';
  if (source.publisher) return 'Reports on a story from ' + source.publisher;
  return 'Reports on a news story';
}

export function sourceLinkLabel(source: Pick<HeadlineSource, 'kind'>) {
  if (source.kind === 'video') return 'Watch the video';
  return 'Read the story';
}
export interface QueuedHeadline extends ContentHeadline {
  position: number;
  writing: Pick<WritingJob, 'state' | 'writerId' | 'error' | 'requestedAt'> | null;
}
export interface ContentQueue {
  pace: { count: number; period: ContentPeriod };
  autopilot: boolean;
  counts: Record<HeadlineState | 'prioritized', number>;
  items: QueuedHeadline[];
}
export interface SkippedHeadline {
  index: number;
  headline: string | null;
  code: string;
  reason: string;
}
export interface AddedHeadlines {
  inserted: ContentHeadline[];
  skipped: SkippedHeadline[];
  summary: { inserted: number; skipped: number };
}
export interface ContentSuggestions {
  inserted: ContentHeadline[];
  summary: { inserted: number; available: number; refused: number; runs: number };
}

export function paceLabel(count: number, period: ContentPeriod) {
  if (count === 0) return 'Nothing is written on its own';
  if (count === 1) return 'One article a ' + period;
  return count + ' articles a ' + period;
}

export function externalLinksLabel(settings: Pick<ContentSettings, 'nofollowExternalLinks' | 'followedDomains'>) {
  if (!settings.nofollowExternalLinks) return 'Followed';
  if (!settings.followedDomains.length) return 'Marked nofollow';
  return 'Marked nofollow, except ' + settings.followedDomains.join(', ');
}

// One headline per line, blank lines dropped, at most what one request takes.
export function headlineLines(text: string) {
  return text.split(/\r?\n/).map(line => line.trim()).filter(Boolean).slice(0, 100);
}

export function listFrom(text: string) {
  return text.split(',').map(item => item.trim()).filter(Boolean).slice(0, 50);
}

export function evidenceLine(evidence: HeadlineEvidence | null) {
  if (!evidence) return null;
  const parts: string[] = [];
  if (evidence.volume !== null) parts.push(evidence.volume.toLocaleString('en-US') + ' searches a month');
  if (evidence.difficulty !== null) parts.push('difficulty ' + Math.round(evidence.difficulty));
  if (evidence.competitor && evidence.position) parts.push(evidence.competitor + ' ranks ' + evidence.position);
  if (evidence.kind === 'keyword-suggestion') parts.push('search suggestion');
  if (!parts.length) return 'From the query "' + evidence.keyword + '"';
  return 'From "' + evidence.keyword + '": ' + parts.join(', ');
}

export function skippedLine(item: SkippedHeadline) {
  const name = item.headline ? '"' + item.headline + '"' : 'line ' + (item.index + 1);
  return 'Skipped ' + name + '. ' + item.reason;
}

export function suggestionsResult(result: ContentSuggestions) {
  const { inserted, available, refused } = result.summary;
  if (inserted === 0 && available === 0) return 'Every researched query is already in the plan. Run more keyword research for new ideas.';
  if (inserted === 0) return 'No new headline passed your settings. ' + refused + ' queries were ruled out.';
  const added = inserted === 1 ? 'One headline added.' : inserted + ' headlines added.';
  if (!refused) return added;
  return added + ' ' + refused + ' queries were ruled out by your settings or the open headlines.';
}

export type ArticleState = 'draft' | 'approved';
export type ArticleOrigin = 'agent' | 'manual' | 'pinler' | 'template';
export interface ArticleCheck {
  code: string;
  severity: 'blocking' | 'warning';
  message: string;
}
export interface ArticleSummary {
  toolTitle: string | null;
  id: string;
  headlineId: string;
  title: string;
  slug: string;
  metaDescription: string;
  sources: string[];
  cover: ArticleCover | null;
  language: string;
  checks: ArticleCheck[];
  state: ArticleState;
  origin: ArticleOrigin;
  revision: number;
  contentHash: string;
  approvedAt: string | null;
  publishedRevision: number | null;
  publishedAt: string | null;
  updatedAt: string;
  wordCount: number;
  blocking: number;
  warnings: number;
}
export interface ContentArticle extends ArticleSummary {
  markdown: string;
  tool: ArticleTool | null;
  // The page the tool runs in on the published site.
  toolPage: string | null;
  // Pinler's last writing of the tool, or null when it was never asked.
  toolWriting: ToolWritingJob | null;
  jsonLd: Record<string, unknown>;
  headline: ContentHeadline;
}
export interface ArticleVersionSummary {
  id: string;
  toolTitle: string | null;
  revision: number;
  title: string;
  cover: ArticleCover | null;
  origin: ArticleOrigin;
  contentHash: string;
  createdAt: string;
  wordCount: number;
}
export interface ArticleFields {
  title: string;
  slug: string;
  metaDescription: string;
  markdown: string;
  sources: string[];
}

const origins: Record<ArticleOrigin, string> = { agent: 'your agent', manual: 'you', pinler: 'Pinler', template: 'a page set' };

export function originLabel(origin: ArticleOrigin) {
  return origins[origin];
}

// One URL per line, blank lines dropped, at most what one article lists.
export function sourceLines(text: string) {
  return text.split(/\r?\n/).map(line => line.trim()).filter(Boolean).slice(0, 50);
}

export function checksLabel(blocking: number, warnings: number) {
  const parts: string[] = [];
  if (blocking) parts.push(blocking + ' to fix');
  if (warnings) parts.push(warnings === 1 ? '1 warning' : warnings + ' warnings');
  if (!parts.length) return 'All checks pass';
  return parts.join(', ');
}

// One check code can come back once per finding, such as one per quote missing from the page.
export function checkKey(check: ArticleCheck, index: number) {
  return check.code + '-' + index;
}

type ArticleLineFields = Pick<ArticleSummary, 'slug' | 'wordCount' | 'state' | 'revision' | 'publishedRevision'>;

function articleState(article: ArticleLineFields) {
  if (article.publishedRevision === article.revision) return 'Published';
  if (article.state === 'approved') return 'Approved';
  return 'Draft';
}

// A version other than this one is what sites show until this one is published.
export function olderVersionLive(article: Pick<ArticleSummary, 'revision' | 'publishedRevision'>) {
  return article.publishedRevision !== null && article.publishedRevision !== article.revision;
}

export function articleLine(article: ArticleLineFields) {
  const words = article.wordCount === 1 ? '1 word' : article.wordCount.toLocaleString('en-US') + ' words';
  const parts = ['/' + article.slug, words, articleState(article), 'version ' + article.revision];
  if (olderVersionLive(article)) parts.push('version ' + article.publishedRevision + ' is live');
  return parts.join(' · ');
}

// Only the fields a person changed, so an unchanged form saves nothing new.
export function articleChanges(article: ArticleFields, form: ArticleFields) {
  const changes: Partial<ArticleFields> = {};
  if (form.title !== article.title) changes.title = form.title;
  if (form.slug !== article.slug) changes.slug = form.slug;
  if (form.metaDescription !== article.metaDescription) changes.metaDescription = form.metaDescription;
  if (form.markdown !== article.markdown) changes.markdown = form.markdown;
  if (form.sources.join('\n') !== article.sources.join('\n')) changes.sources = form.sources;
  return changes;
}

export interface Writer {
  id: string;
  name: string;
  enabled: boolean;
  configured: boolean;
}

export type WritingState = 'queued' | 'running' | 'done' | 'failed';
export interface WritingJob {
  id: string;
  headlineId: string;
  writerId: string;
  state: WritingState;
  error: string | null;
  articleId: string | null;
  model: string | null;
  requestedAt: string;
  startedAt: string | null;
  finishedAt: string | null;
}

export function writingUnderway(job: Pick<WritingJob, 'state'> | null | undefined) {
  if (!job) return false;
  return job.state === 'queued' || job.state === 'running';
}

export function writingLine(job: Pick<WritingJob, 'state' | 'writerId'>, writers: Pick<Writer, 'id' | 'name'>[]) {
  const name = writers.find(writer => writer.id === job.writerId)?.name ?? 'The writing model';
  if (job.state === 'queued') return name + ' starts on it in a moment.';
  if (job.state === 'running') return name + ' is writing it. This takes a minute or two.';
  if (job.state === 'done') return name + ' wrote the draft. It is under Articles.';
  return 'The last attempt failed.';
}

export function beingWritten(queue: Pick<ContentQueue, 'items'> | null | undefined) {
  if (!queue) return [];
  return queue.items.filter(item => writingUnderway(item.writing)).map(item => item.id);
}

// A headline that was being written and no longer is left a draft or a failure behind.
export function finishedWriting(before: Pick<ContentQueue, 'items'> | undefined, next: Pick<ContentQueue, 'items'>) {
  const stillWriting = new Set(beingWritten(next));
  return beingWritten(before).some(id => !stillWriting.has(id));
}
