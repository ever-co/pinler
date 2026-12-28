import type { Provider } from './models';

export const productKinds = [
  ['mcp-server', 'MCP server'], ['ai-agent', 'AI agent'], ['library', 'Library'], ['cli', 'Command-line tool'],
  ['developer-tool', 'Developer tool'], ['web-app', 'Web app'], ['saas', 'Software as a service'], ['api', 'API'],
  ['dataset', 'Dataset'], ['plugin', 'Plugin'], ['mobile-app', 'Mobile app'], ['desktop-app', 'Desktop app'],
  ['template', 'Template'], ['other', 'Other'],
] as const;
export const pricingModels = [
  ['open-source', 'Open source'], ['free', 'Free'], ['freemium', 'Free with paid plans'], ['paid', 'Paid'],
] as const;
export type ProductKind = typeof productKinds[number][0];
export type Pricing = typeof pricingModels[number][0];
export type SubmissionState = 'draft' | 'approved' | 'sending' | 'uncertain' | 'needs_you' | 'sent' | 'accepted' | 'listed'
  | 'declined' | 'failed' | 'skipped' | 'withdrawn' | 'removed';

export interface RepositoryFacts {
  createdAt: string | null;
  stars: number | null;
  forks: number | null;
  license: string | null;
  archived: boolean;
  releaseCount: number | null;
  firstReleaseAt: string | null;
  pushedAt: string | null;
}
export interface ProductProfile {
  projectId: string;
  revision: number;
  name: string;
  kind: ProductKind;
  summary: string;
  description: string;
  websiteUrl: string | null;
  repositoryUrl: string | null;
  license: string | null;
  pricing: Pricing;
  openSource: boolean;
  categories: string[];
  facts: RepositoryFacts | null;
  factsReadAt: string | null;
}
export interface DestinationSummary {
  id: string;
  name: string;
  kind: 'curated-list' | 'registry' | 'directory' | 'launch-platform';
  url: string;
  description: string | null;
  method: 'github-pull-request' | 'github-issue' | 'registry-api' | 'web-form' | 'none';
  automation: 'automatic' | 'prepared' | 'closed';
  generatedText: 'allowed' | 'disclose' | 'forbidden';
  verifiedAt: string | null;
  stale: boolean;
}
export interface DestinationCandidate {
  site: string;
  citations: number;
}
export interface LinkedList {
  repository: string;
  url: string;
  linkedFrom: { id: string; name: string }[];
}
// Names the first two lists that link to one, then how many more do.
export function linkedFromLabel(sources: { name: string }[]) {
  const names = sources.map(source => source.name);
  if (names.length === 1) return 'linked from ' + names[0];
  if (names.length === 2) return 'linked from ' + names[0] + ' and ' + names[1];
  const more = names.length - 2;
  return 'linked from ' + names[0] + ', ' + names[1] + ' and ' + more + ' more';
}
export function citedTimes(count: number) {
  if (count === 1) return 'cited once';
  return 'cited ' + count + ' times';
}
// Where a person proposes a new destination for the catalog, with the steps and the validator to run.
export const catalogGuide = 'https://github.com/ever-co/pinler/tree/develop/packages/destinations/catalog#proposing-a-change';
export interface Recommendation {
  destination: DestinationSummary;
  score: number;
  reasons: string[];
  eligibility: { eligible: boolean; unmet: { reason: string; qualifiesOn: string | null }[] };
  blockedBy: { destinationId: string; name: string; state: string }[];
  submission: { id: string; state: SubmissionState } | null;
  siteMetrics: SiteMetrics | null;
}
export interface SiteReading {
  value: number;
  readAt: string;
  runId: string;
}
export interface SiteMetrics {
  site: string;
  referringDomains: SiteReading | null;
  monthlyVisits: SiteReading | null;
}
export type SiteFigures = Omit<SiteMetrics, 'site'>;
export interface OwnSiteFigures {
  site: string;
  firstSentAt: string | null;
  before: SiteFigures | null;
  latest: SiteFigures;
}
// A destination's site is measured with two ordinary runs: a backlinks summary for authority and a domain overview for reach.
export const measuredCapabilities = ['backlinks', 'domain'] as const;
const wholeNumber = new Intl.NumberFormat('en-US', { maximumFractionDigits: 0 });
export function siteFacts(metrics: SiteMetrics) {
  const facts: string[] = [];
  const { referringDomains, monthlyVisits } = metrics;
  if (referringDomains) facts.push(wholeNumber.format(referringDomains.value) + ' referring domains, read ' + referringDomains.readAt + '.');
  if (monthlyVisits) facts.push('About ' + wholeNumber.format(monthlyVisits.value) + ' visits a month, read ' + monthlyVisits.readAt + '.');
  if (!facts.length) facts.push(metrics.site + ' is not measured yet.');
  return facts.join(' ');
}
export const rankingGoals = [
  ['fit', 'Fit for this product'], ['authority', 'Authority: referring domains'], ['reach', 'Reach: visits a month'],
] as const;
export type RankingGoal = typeof rankingGoals[number][0];
export function goalOf(value: string): RankingGoal {
  const found = rankingGoals.find(([key]) => key === value);
  return found?.[0] ?? 'fit';
}
export function measuredFor(goal: RankingGoal, metrics: SiteMetrics | null) {
  if (goal === 'authority') return Boolean(metrics?.referringDomains);
  if (goal === 'reach') return Boolean(metrics?.monthlyVisits);
  return true;
}
export function hasReading(metrics: SiteFigures) {
  return Boolean(metrics.referringDomains || metrics.monthlyVisits);
}
function sameReadings(before: SiteFigures, latest: SiteFigures) {
  const sameAuthority = before.referringDomains?.runId === latest.referringDomains?.runId;
  const sameReach = before.monthlyVisits?.runId === latest.monthlyVisits?.runId;
  return sameAuthority && sameReach;
}
function referringChange(before: SiteFigures, latest: SiteFigures) {
  const from = before.referringDomains;
  const to = latest.referringDomains;
  if (!from || !to) return null;
  if (from.runId === to.runId) return null;
  const change = to.value - from.value;
  if (change > 0) return wholeNumber.format(change) + ' more referring domains than before.';
  if (change < 0) return wholeNumber.format(-change) + ' fewer referring domains than before.';
  return 'As many referring domains as before.';
}
function beforeNote(site: string, before: SiteFigures, sentOn: string) {
  if (hasReading(before)) return site + ' before the first entry went out on ' + sentOn + ': ' + siteFacts({ site, ...before });
  return site + ' was not measured before the first entry went out on ' + sentOn + '.';
}
// What the listings changed on the product's own site, as read: its figures before the first entry went out, then its newest
// ones. A report states only these facts, since its reader cannot measure the site.
export function reportSiteNotes(own: OwnSiteFigures) {
  if (!hasReading(own.latest)) return [];
  const latest = siteFacts({ site: own.site, ...own.latest });
  const before = own.before;
  const sentOn = own.firstSentAt?.slice(0, 10);
  if (!before || !sentOn) return [own.site + ' before any entry went out: ' + latest];
  const notes = [beforeNote(own.site, before, sentOn)];
  if (sameReadings(before, own.latest)) return notes;
  notes.push('Now: ' + latest);
  const change = referringChange(before, own.latest);
  if (change) notes.push(change);
  return notes;
}
// The same facts in the workspace, which also says when to measure the site.
export function ownSiteNotes(own: OwnSiteFigures) {
  const before = own.before;
  const sentOn = own.firstSentAt?.slice(0, 10);
  const measured = hasReading(own.latest);
  const sent = Boolean(before && sentOn);
  if (!measured && !sent) return [own.site + ' is not measured yet. Measure it before the first entry goes out to see what the listings change.'];
  if (!measured) return [own.site + ' was not measured before the first entry went out on ' + sentOn + '. Measure it now to follow it from here.'];
  const notes = reportSiteNotes(own);
  if (!before || !sentOn) return notes;
  if (sameReadings(before, own.latest)) notes.push('No reading since then. Measure again to compare.');
  return notes;
}
interface MeteredEstimate {
  meteredRuns: number;
  plannedCalls: number | null;
  cost: { currency: string; minimum: number; maximum: number; samples: number } | null;
}
// Measuring starts both runs together, so the person reads one total. A cost is summed only when every run reports one in the same currency.
export function combineEstimates(estimates: MeteredEstimate[]): MeteredEstimate {
  const meteredRuns = estimates.reduce((total, item) => total + item.meteredRuns, 0);
  const calls = estimates.map(item => item.plannedCalls);
  let plannedCalls: number | null = null;
  if (calls.every(count => count !== null)) plannedCalls = calls.reduce((total, count) => total + count, 0);
  const costs = estimates.map(item => item.cost);
  const currency = costs[0]?.currency;
  const comparable = costs.every(cost => cost !== null && cost.currency === currency);
  if (!comparable || !currency) return { meteredRuns, plannedCalls, cost: null };
  const known = costs.filter(cost => cost !== null);
  const cost = { currency, minimum: known.reduce((total, item) => total + item.minimum, 0),
    maximum: known.reduce((total, item) => total + item.maximum, 0), samples: Math.min(...known.map(item => item.samples)) };
  return { meteredRuns, plannedCalls, cost };
}
export function measuringProvider(providers: Provider[] | undefined) {
  const offersBoth = (provider: Provider) => measuredCapabilities.every(capability => Boolean(provider.operations?.[capability]));
  return providers?.find(provider => provider.configured && offersBoth(provider)) ?? null;
}
export interface PreparedChange {
  method: DestinationSummary['method'];
  repository: string | null;
  base: { branch: string; sha: string } | null;
  file: string | null;
  entry: string | null;
  line: number | null;
  before: string | null;
  after: string | null;
  section: string | null;
  content: string | null;
  pullRequest: { title: string; body: string } | null;
  issue: { repository: string; title: string; body: string } | null;
  form: { url: string } | null;
  checklist: string[];
  summary?: string;
  registry?: { api: 'mcp-registry'; name: string };
}
export interface Receipt {
  kind: 'pull-request' | 'issue' | 'form' | 'listing';
  url: string;
  number?: number;
}
// One line of the results report, as the API gives it.
export interface SubmissionReportLine {
  submissionId: string;
  destinationId: string;
  destination: string | null;
  destinationKind: string | null;
  method: string | null;
  state: SubmissionState;
  route: string | null;
  address: string | null;
  preparedAt: string;
  sentAt: string | null;
  stateSince: string | null;
  lastCheckedAt: string | null;
  link: { found: boolean; href: string | null; rel: string[]; followed: boolean } | null;
  indexable: boolean | null;
}
export interface Submission {
  id: string;
  destinationId: string;
  state: SubmissionState;
  route: 'agent' | 'manual' | 'connection' | null;
  approvedHash: string | null;
  approvedAt: string | null;
  receipt: Receipt | null;
  lastCheckedAt: string | null;
  error: string | null;
  section: string | null;
  entryOverride: string | null;
  change: PreparedChange;
  contentHash: string;
  problems: { code: string; message: string }[];
  sections: string[];
  updatedAt: string;
  destination: DestinationSummary | null;
}
export interface Handoff {
  submissionId: string;
  state: SubmissionState;
  contentHash: string;
  steps: string[];
  manualLink: string | null;
  receipt: Receipt | null;
}
export interface SubmissionDetail extends Submission {
  events: { id: string; kind: string; state: SubmissionState; detail: Record<string, unknown>; createdAt: string }[];
}
export interface SubmissionSummary {
  prepared: number;
  sending: number;
  needsYou: number;
  sent: number;
  accepted: number;
  listed: number;
  closed: number;
  ownSite: OwnSiteFigures | null;
}

const methodLabels: Record<DestinationSummary['method'], string> = {
  'github-pull-request': 'Pull request', 'github-issue': 'GitHub issue', 'registry-api': 'Registry publish',
  'web-form': 'Web form', none: 'Indexes by itself',
};
const kindLabels: Record<DestinationSummary['kind'], string> = {
  'curated-list': 'Curated list', registry: 'Registry', directory: 'Directory', 'launch-platform': 'Launch platform',
};
export function routeLabel(destination: DestinationSummary) {
  return kindLabels[destination.kind] + ' · ' + methodLabels[destination.method];
}
export function displayDate(value: string | null) {
  if (!value) return 'Unknown';
  const time = new Date(value);
  if (Number.isNaN(time.getTime())) return 'Unknown';
  return new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' }).format(time);
}
// The checklist names the rules page as its last line, so it can be offered as a link.
export function rulesLink(line: string) {
  if (!line.startsWith('Rules: ')) return null;
  return line.slice('Rules: '.length);
}
// Results first, then what is still moving, then what ended without a listing.
const reportRank: Record<SubmissionState, number> = {
  listed: 0, accepted: 1, sent: 2, needs_you: 3, sending: 4, uncertain: 5, approved: 6, draft: 7,
  declined: 8, removed: 9, failed: 10, skipped: 11, withdrawn: 12,
};
export interface SharedSubmissionReport {
  product: { name: string; kind: string; summary: string };
  expiresAt: string;
  entries: SubmissionReportLine[];
  ownSite: OwnSiteFigures | null;
}
export interface ReportShare {
  shared: boolean;
  expiresAt: string | null;
}
export interface IssuedReportShare {
  token: string;
  expiresAt: string;
}
export function isReportShareToken(value: string) {
  return /^pssr_[A-Za-z0-9_-]{43}$/.test(value);
}
// The token stays in the fragment, which browsers never send to a server.
export function reportShareLink(origin: string, projectId: string, token: string) {
  return origin + '/shared/submissions/' + encodeURIComponent(projectId) + '#' + token;
}
export interface ListingBadge {
  enabled: boolean;
  badgeId: string | null;
  createdAt: string | null;
}
export interface ListingEvidence {
  destination: string | null;
  destinationKind: string | null;
  address: string | null;
  listedSince: string;
  lastCheckedAt: string | null;
}
export interface ListingBadgeEvidence {
  product: { name: string; kind: string; summary: string };
  listed: number;
  entries: ListingEvidence[];
}
export function isListingBadgeId(value: string) {
  return /^plb_[A-Za-z0-9_-]{22}$/.test(value);
}
export function listingBadgeImagePath(badgeId: string) {
  return '/listed/' + badgeId + '/badge.svg';
}
// What to paste in a README or a web page: the image, linked to the page that proves each listing.
export function listingBadgeCode(origin: string, badgeId: string) {
  const alt = 'Sites that list this product';
  const page = origin + '/listed/' + badgeId;
  const image = origin + listingBadgeImagePath(badgeId);
  return {
    markdown: '[![' + alt + '](' + image + ')](' + page + ')',
    html: '<a href="' + page + '"><img src="' + image + '" alt="' + alt + '" height="20"></a>',
  };
}
export function listedOn(count: number) {
  if (count === 0) return 'Not listed on any site yet.';
  if (count === 1) return 'Listed on 1 site.';
  return 'Listed on ' + count + ' sites.';
}
// How many entries of a report stand in each state. States no entry is in are left out.
export function reportCounts(lines: Pick<SubmissionReportLine, 'state'>[]) {
  const counts = new Map<SubmissionState, number>();
  for (const line of lines) {
    const count = counts.get(line.state) ?? 0;
    counts.set(line.state, count + 1);
  }
  const states = [...counts.keys()].sort((a, b) => reportRank[a] - reportRank[b]);
  return states.map(state => ({ state, count: counts.get(state) ?? 0 }));
}
const senders: Record<string, string> = { agent: 'Your agent', manual: 'You', connection: 'Pinler' };
// Who sent a report entry: the person, their agent, or Pinler through the GitHub connection.
export function sentByLabel(route: string | null) {
  if (!route) return 'Not sent';
  return senders[route] ?? route;
}
export function stateLabel(state: SubmissionState) {
  if (state === 'needs_you') return 'needs you';
  return state;
}
export function receiptLabel(receipt: Receipt, change: PreparedChange) {
  if (receipt.kind === 'pull-request') return 'Pull request #' + receipt.number;
  if (receipt.kind === 'issue') return 'Issue #' + receipt.number;
  if (receipt.kind === 'form') return 'Confirmation page';
  if (change.registry) return 'Registry listing';
  return 'Listing page';
}
// A form answered with a confirmation page. The listing page can still be recorded once the destination shows it.
export function awaitsListingPage(item: SubmissionDetail) {
  return item.state === 'sent' && item.receipt?.kind === 'form';
}
export function addressLabel(method: DestinationSummary['method']) {
  if (method === 'github-issue') return 'Issue address';
  if (method === 'web-form') return 'Listing or confirmation address';
  if (method === 'registry-api') return 'Registry address';
  return 'Pull request address';
}
// The API approves only an entry an agent or the person has a way to send, and the page offers the same choice.
export function canBeSent(change: PreparedChange) {
  if (change.method === 'github-pull-request') return Boolean(change.repository && change.base);
  if (change.method === 'github-issue') return change.issue !== null;
  if (change.method === 'web-form') return change.form !== null;
  if (change.method === 'registry-api') return change.registry !== undefined;
  return false;
}
// A Markdown list takes the rewritten text as its line and a registry as its description. Any other destination takes
// it as its own summary.
export function rewriteLabels(change: PreparedChange) {
  if (change.registry) {
    return { title: 'Rewrite the description', save: 'Use this description', reset: 'Return to the profile summary' };
  }
  if (change.entry !== null) {
    return { title: 'Rewrite the entry', save: 'Use this entry', reset: 'Return to the generated entry' };
  }
  return { title: 'Write a summary for this destination', save: 'Use this summary', reset: 'Return to the profile summary' };
}
export interface SummarySuggestion {
  writerId: string;
  summary: string;
  entry: string;
  maxLength: number;
  model: string | null;
  inputTokens: number | null;
  outputTokens: number | null;
}
// A destination that refuses generated text never gets the model's offer.
export function canWriteSummary(destination: DestinationSummary | null) {
  if (!destination) return false;
  return destination.generatedText !== 'forbidden';
}
export function writtenSummaryNote(writerName: string, suggestion: SummarySuggestion) {
  return writerName + ' wrote this from your product profile, ' + suggestion.summary.length + ' of ' + suggestion.maxLength
    + ' characters. Read it before you use it.';
}
export function rewritePlaceholder(change: PreparedChange, profileSummary: string) {
  if (change.entry === null) return profileSummary;
  return change.entry.replace(/^\s*[-*+]\s+/, '');
}
// Where the prepared text goes: a line of a list file, a new file in a repository, or server.json for a registry server.
export function fileLocation(change: PreparedChange) {
  const parts = [change.registry?.name ?? change.repository, change.file];
  if (change.line !== null) parts.push('line ' + change.line);
  return parts.filter(Boolean).join(' · ');
}
export const editableStates: SubmissionState[] = ['draft', 'approved'];
export const followedStates: SubmissionState[] = ['sent', 'needs_you'];
export function followsThread(receipt: Receipt) {
  return receipt.kind === 'pull-request' || receipt.kind === 'issue';
}
// A listing stays followed while it shows the product, so a removal shows. A confirmation page is not followed.
export function checkableStates(receipt: Receipt): SubmissionState[] {
  if (receipt.kind === 'listing') return ['sent', 'listed'];
  if (followsThread(receipt)) return followedStates;
  return [];
}
// The latest check that moved the entry says why, and where on GitHub to answer.
export function latestCheck(events: SubmissionDetail['events']) {
  const event = events.find(item => item.kind === 'checked');
  if (!event) return null;
  const reason = typeof event.detail.reason === 'string' ? event.detail.reason : null;
  const url = typeof event.detail.url === 'string' ? event.detail.url : null;
  return { reason, url };
}
export type SearchState = 'seen' | 'not-seen' | 'unreadable';
const searchStates: readonly string[] = ['seen', 'not-seen', 'unreadable'];
const preparedKinds = ['prepared', 'edited', 'refreshed', 'changed'];
// What the destination's own search showed the last time Pinler prepared the entry.
export function latestSearch(events: SubmissionDetail['events']) {
  const event = events.find(item => preparedKinds.includes(item.kind));
  const search = event?.detail.search as { url?: unknown; state?: unknown } | undefined;
  if (!search) return null;
  if (typeof search.url !== 'string') return null;
  if (typeof search.state !== 'string') return null;
  if (!searchStates.includes(search.state)) return null;
  return { url: search.url, state: search.state as SearchState };
}
// A search that shows the product is already a problem on the entry, so that outcome gets only the link.
export function searchNote(state: SearchState, destination: string) {
  if (state === 'not-seen') return 'Pinler searched ' + destination + ' and found no listing for this product.';
  if (state === 'unreadable') return 'Pinler could not read the search of ' + destination + '. Check it before you send the entry.';
  return null;
}
export interface ListingLink {
  href: string;
  rel: string[];
}
const linkKinds = ['checked', 'linked'];
// The link the listing page gave the product at the last check that read one. Null means the page had no link.
export function latestLink(events: SubmissionDetail['events']) {
  const event = events.find(item => linkKinds.includes(item.kind) && 'link' in item.detail);
  if (!event) return null;
  const link = event.detail.link as { href?: unknown; rel?: unknown } | null;
  if (link === null) return { link: null };
  if (typeof link.href !== 'string') return null;
  if (!Array.isArray(link.rel)) return null;
  const rel = link.rel.filter((word): word is string => typeof word === 'string');
  const found: ListingLink = { href: link.href, rel };
  return { link: found };
}
const unfollowedWords = ['nofollow', 'ugc', 'sponsored'];
// Search engines count a link the page lets them follow. The rel words name the ones they may skip.
export function linkNote(link: ListingLink | null) {
  if (!link) return 'The listing page has no link to your website or repository.';
  const marks = link.rel.filter(word => unfollowedWords.includes(word));
  if (!marks.length) return 'The listing links to your product, and search engines can follow that link.';
  return 'The listing links to your product, marked ' + marks.join(' and ') + ', so search engines may not count it.';
}
// Whether the listing page let search engines index it at the last check that read it. Null when no check did.
export function latestIndexing(events: SubmissionDetail['events']) {
  const event = events.find(item => linkKinds.includes(item.kind) && typeof item.detail.indexable === 'boolean');
  if (!event) return null;
  return event.detail.indexable as boolean;
}
// Only a page that asks search engines to leave it out is worth a line.
export function indexNote(indexable: boolean | null) {
  if (indexable !== false) return null;
  return 'The listing page asks search engines not to index it, so search results will not show it.';
}
type ReportLink = SubmissionReportLine['link'];
function reportLinkFact(link: ReportLink) {
  if (!link) return null;
  if (!link.found) return 'No link found';
  if (link.followed) return 'Link followed';
  return 'Link not followed';
}
// What the last check read on a live listing's page, kept short enough for a table cell.
export function listingFacts(line: Pick<SubmissionReportLine, 'link' | 'indexable'>) {
  const facts: string[] = [];
  const link = reportLinkFact(line.link);
  if (link) facts.push(link);
  if (line.indexable === false) facts.push('Page hidden from search');
  return facts;
}
export function sentAt(item: SubmissionDetail) {
  const sent = item.events.find(event => event.kind === 'sent');
  return sent?.createdAt ?? item.updatedAt;
}
export const withdrawableStates: SubmissionState[] = ['draft', 'approved', 'needs_you', 'uncertain'];
export const campaignPaces = [['day', 'day'], ['week', 'week']] as const;
export type CampaignPace = typeof campaignPaces[number][0];
export type DueStep = 'prepare' | 'approve' | 'send';
export interface CampaignTarget {
  destinationId: string;
  destination: DestinationSummary | null;
  state: 'proposed' | 'approved' | 'dropped';
  position: number;
  decidedAt: string | null;
  submission: { id: string; state: SubmissionState } | null;
  next: DueStep | null;
}
export interface CampaignSettings {
  goal: RankingGoal;
  size: number;
  paceCount: number;
  pacePer: CampaignPace;
  paused: boolean;
}
export interface SubmissionCampaign {
  campaign: (CampaignSettings & { createdAt: string; updatedAt: string }) | null;
  targets: CampaignTarget[];
  pace: { count: number; per: CampaignPace; sent: number; remaining: number } | null;
  due: CampaignTarget[];
}
export function paceOf(value: string): CampaignPace {
  if (value === 'week') return 'week';
  return 'day';
}
const paceWindows: Record<CampaignPace, string> = { day: 'the last 24 hours', week: 'the last 7 days' };
function entries(count: number) {
  if (count === 1) return '1 entry';
  return count + ' entries';
}
export function paceSummary(pace: NonNullable<SubmissionCampaign['pace']>) {
  return 'Up to ' + entries(pace.count) + ' a ' + pace.per + '. ' + pace.sent + ' sent in ' + paceWindows[pace.per] + '.';
}
export const nextSteps: Record<DueStep, string> = {
  prepare: 'Prepare the entry', approve: 'Review and approve the entry', send: 'Send the approved entry',
};
// Says why nothing is due, so an empty list never reads as a finished campaign.
export function dueNote(view: SubmissionCampaign) {
  if (!view.campaign || !view.pace) return null;
  if (view.campaign.paused) return 'The campaign is paused. Nothing comes due until you resume it.';
  if (view.due.length) return null;
  const waiting = view.targets.some(target => target.next !== null);
  if (!waiting) return 'Nothing is due. Approve targets and their entries come due at the campaign pace.';
  return 'The pace is reached for ' + paceWindows[view.pace.per] + '. The next entries come due as earlier ones leave that window.';
}
export function targetStatus(target: CampaignTarget) {
  if (!target.destination) return 'No longer in the catalog';
  if (target.state === 'proposed') return 'Proposed';
  if (target.state === 'dropped') return 'Dropped';
  if (target.submission) return 'Approved, entry ' + stateLabel(target.submission.state);
  return 'Approved';
}

// The API suggests other destinations only once a destination removed or declined the entry.
export const replaceableStates: SubmissionState[] = ['declined', 'removed'];
// Pinler opens pull requests only, on lists that allow it. Other entries go out from the person's agent or by hand.
export function pinlerSends(item: Submission) {
  const automatic = item.destination?.automation === 'automatic';
  return automatic && item.destination?.method === 'github-pull-request';
}
