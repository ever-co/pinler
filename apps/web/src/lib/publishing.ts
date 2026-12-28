export interface ContentWebhook {
  id: string;
  url: string;
  enabled: boolean;
  createdAt: string;
  updatedAt: string;
}
export interface CreatedWebhook extends ContentWebhook {
  secret: string;
}
export type ContentEvent = 'article.published' | 'article.unpublished';
export type DeliveryState = 'queued' | 'sending' | 'delivered' | 'failed';
export interface ContentDelivery {
  id: string;
  webhookId: string;
  articleId: string;
  articleTitle: string;
  event: ContentEvent;
  revision: number | null;
  state: DeliveryState;
  attempts: number;
  availableAt: string;
  responseStatus: number | null;
  error: string | null;
  deliveredAt: string | null;
  createdAt: string;
  updatedAt: string;
}

// Something Pinler sends with retries: a webhook delivery or an IndexNow submission.
export interface SendAttempt {
  state: string;
  availableAt: string;
  error: string | null;
}

export const eventLabels: Record<ContentEvent, string> = {
  'article.published': 'Published',
  'article.unpublished': 'Unpublished',
};

function pending(attempt: SendAttempt) {
  return attempt.state === 'queued' || attempt.state === 'sending';
}

export function attemptLine(subject: string, attempt: SendAttempt, received: string) {
  if (attempt.state === 'sending') return subject + ': sending now.';
  if (attempt.state === 'failed') return subject + ': not sent. ' + attempt.error;
  if (retryWaiting(attempt)) return subject + ': Pinler tries again. ' + attempt.error;
  if (pending(attempt)) return subject + ': waiting to be sent.';
  return subject + ': ' + received;
}

export function deliveryLine(delivery: ContentDelivery) {
  const subject = eventLabels[delivery.event] + ' "' + delivery.articleTitle + '"';
  return attemptLine(subject, delivery, 'the site received it.');
}

// A failed attempt with more to come. Its next try is at availableAt.
export function retryWaiting(attempt: SendAttempt) {
  return attempt.state === 'queued' && attempt.error !== null;
}

// It can be sent again once Pinler stopped working on it, or right away instead of waiting for the next try.
export function canSendAgain(attempt: SendAttempt) {
  if (retryWaiting(attempt)) return true;
  return !pending(attempt);
}

const soon = 2 * 60_000;

// Worth refreshing while something is about to go out. A retry hours away is not.
export function sendingSoon(attempts: SendAttempt[] | undefined, now = Date.now()) {
  return (attempts ?? []).some(attempt => {
    const sending = attempt.state === 'sending';
    const dueShortly = attempt.state === 'queued' && Date.parse(attempt.availableAt) - now < soon;
    return sending || dueShortly;
  });
}

export function publishedPath(projectId: string) {
  return '/v1/projects/' + projectId + '/content/published';
}

export interface ContentSite {
  articleAddress: string | null;
  indexNow: boolean;
  indexNowKey: string | null;
  keyLocation: string | null;
  updatedAt: string | null;
}
export interface IndexKeyCheck {
  keyLocation: string;
  found: boolean;
  message: string;
}
export type IndexPingState = 'queued' | 'sending' | 'sent' | 'failed';
export interface IndexPing {
  id: string;
  articleId: string;
  articleTitle: string;
  event: ContentEvent;
  url: string;
  state: IndexPingState;
  attempts: number;
  availableAt: string;
  responseStatus: number | null;
  error: string | null;
  sentAt: string | null;
  createdAt: string;
  updatedAt: string;
}

// A slug change sends both addresses for the same article, so the line names the address, not the title.
export function pingLine(ping: IndexPing) {
  return attemptLine(eventLabels[ping.event] + ' ' + ping.url, ping, 'search engines received it.');
}

export function addressExample(domain: string) {
  return 'https://' + domain + '/blog/{slug}';
}

export type ArticleExtension = 'md' | 'mdx';
export interface ContentRepository {
  repository: string | null;
  branch: string | null;
  folder: string;
  extension: ArticleExtension;
  enabled: boolean;
  updatedAt: string | null;
}
export interface RepositoryCheck {
  repository: string;
  login: string | null;
  found: boolean;
  canPush: boolean;
  defaultBranch: string | null;
  message: string;
}
export type RepositorySyncState = 'queued' | 'sending' | 'opened' | 'unchanged' | 'failed';
export interface RepositorySync {
  id: string;
  articleId: string;
  articleTitle: string;
  event: ContentEvent;
  revision: number | null;
  repository: string;
  path: string;
  previousPath: string | null;
  branch: string | null;
  pullRequestNumber: number | null;
  pullRequestUrl: string | null;
  state: RepositorySyncState;
  attempts: number;
  availableAt: string;
  error: string | null;
  sentAt: string | null;
  createdAt: string;
  updatedAt: string;
}

export function syncLine(sync: RepositorySync) {
  const subject = eventLabels[sync.event] + ' "' + sync.articleTitle + '"';
  let outcome = 'the repository already matches it.';
  if (sync.pullRequestNumber !== null) outcome = 'pull request #' + sync.pullRequestNumber + ' on ' + sync.repository + ' carries it.';
  return attemptLine(subject, sync, outcome);
}

// Where the next published article lands, for example content/blog/my-article.md.
export function articleFileExample(repository: Pick<ContentRepository, 'folder' | 'extension'>) {
  const file = 'my-article.' + repository.extension;
  if (!repository.folder) return file;
  return repository.folder + '/' + file;
}

export type CmsKind = 'wordpress' | 'ghost';
export type CmsPublishMode = 'publish' | 'draft';
export interface CmsConnection {
  id: string;
  kind: CmsKind;
  siteUrl: string;
  login: string | null;
  publishAs: CmsPublishMode;
  enabled: boolean;
  createdAt: string;
  updatedAt: string;
}
export interface CmsCheck {
  ok: boolean;
  message: string;
}
export type CmsSyncState = 'queued' | 'sending' | 'sent' | 'unchanged' | 'failed';
export interface CmsSync {
  id: string;
  connectionId: string;
  articleId: string;
  articleTitle: string;
  event: ContentEvent;
  revision: number | null;
  state: CmsSyncState;
  attempts: number;
  availableAt: string;
  error: string | null;
  remoteId: string | null;
  remoteUrl: string | null;
  sentAt: string | null;
  createdAt: string;
  updatedAt: string;
}

export const cmsKindLabels: Record<CmsKind, string> = { wordpress: 'WordPress', ghost: 'Ghost' };

// Who Pinler posts as, and whether the posts go live or wait as drafts.
export function connectionLine(connection: CmsConnection) {
  if (!connection.enabled) return 'Off. Changes are not sent while it is off.';
  let line = cmsKindLabels[connection.kind];
  if (connection.login) line += ', as ' + connection.login;
  if (connection.publishAs === 'draft') return line + '. Posts wait as drafts for you to publish on the site.';
  return line + '. Posts go live when you publish here.';
}

export function cmsSyncLine(sync: CmsSync) {
  const subject = eventLabels[sync.event] + ' "' + sync.articleTitle + '"';
  let outcome = 'the post already matches it.';
  const sent = sync.state === 'sent';
  const takenDown = sync.event === 'article.unpublished';
  if (sent) outcome = 'the site has the post.';
  if (sent && takenDown) outcome = 'the post is a draft again.';
  return attemptLine(subject, sync, outcome);
}

export type IndexCheckState = 'waiting' | 'checking' | 'indexed' | 'not_indexed' | 'failed' | 'stopped';
export interface IndexCheck {
  id: string;
  articleId: string;
  articleTitle: string;
  url: string;
  state: IndexCheckState;
  startedAt: string;
  checks: number;
  attempts: number;
  availableAt: string;
  verdict: string | null;
  coverage: string | null;
  lastCrawlAt: string | null;
  reportUrl: string | null;
  error: string | null;
  checkedAt: string | null;
  createdAt: string;
  updatedAt: string;
}

export function shortDate(value: string) {
  return new Date(value).toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
}

function searchConsoleSaid(check: IndexCheck) {
  if (!check.coverage) return '';
  return ' Search Console: ' + check.coverage + '.';
}

function lastCrawl(check: IndexCheck) {
  if (!check.lastCrawlAt) return '';
  return ' Last crawled ' + shortDate(check.lastCrawlAt) + '.';
}

// What Google knows about one address, in Search Console's own words when it gave them. A slug change leaves the
// old address in the list, so the line names the address.
export function indexCheckLine(check: IndexCheck) {
  const subject = check.url + ': ';
  if (check.state === 'checking') return subject + 'asking Search Console now.';
  if (check.state === 'indexed') return subject + 'on Google.' + lastCrawl(check);
  if (check.state === 'failed') return subject + 'not checked. ' + check.error;
  if (check.state === 'stopped') return subject + 'checks stopped. ' + check.error;
  if (check.state === 'not_indexed') return subject + 'not on Google at the last check.' + searchConsoleSaid(check);
  if (check.error) {
    return subject + check.error + ' Pinler asks again at ' + new Date(check.availableAt).toLocaleString() + '.';
  }
  if (check.checks === 0) return subject + 'first check on ' + shortDate(check.availableAt) + '.';
  return subject + 'not on Google yet.' + searchConsoleSaid(check) + ' Next check on ' + shortDate(check.availableAt) + '.';
}

// A stopped check belongs to an address the article left, so asking again would ask about another address.
export function canCheckNow(check: IndexCheck) {
  const asking = check.state === 'checking';
  const stopped = check.state === 'stopped';
  return !asking && !stopped;
}

// Worth refreshing while Search Console is being asked, or is about to be.
export function checkingSoon(checks: IndexCheck[] | undefined, now = Date.now()) {
  return (checks ?? []).some(check => {
    const asking = check.state === 'checking';
    const dueShortly = check.state === 'waiting' && Date.parse(check.availableAt) - now < soon;
    return asking || dueShortly;
  });
}

// Published articles with no check yet, for example ones that went live before Search Console was connected.
export function uncheckedArticles<T extends { id: string; publishedRevision: number | null }>(articles: T[],
  checks: IndexCheck[]) {
  const checked = new Set(checks.map(check => check.articleId));
  return articles.filter(article => {
    const published = article.publishedRevision !== null;
    return published && !checked.has(article.id);
  });
}
