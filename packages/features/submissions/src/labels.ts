// SPDX-License-Identifier: Apache-2.0
// What the screens of submissions say about an entry, a destination and a campaign, read from the answers of the API.
import type {
  BusinessDetails,
  CampaignAuthority,
  CampaignTarget,
  DestinationSiteMetrics,
  DestinationSummary,
  FoundDestination,
  LocalListing,
  OwnSiteFigures,
  ReadinessCheck,
  SiteFigures,
  SubmissionCampaign,
  SubmissionDetail,
  SubmissionEvent,
  SubmissionReportLine,
  SubmissionSummarySuggestion,
} from '@ever-pinler/runtime-api-client/api';
import type { CsvRow } from '@ever-pinler/kit-ui';
import { inEnglish, inBrowserLanguage, listWords } from '@ever-pinler/runtime-strings';
import { text } from './texts/texts.ts';

export type SubmissionState = SubmissionDetail['state'];
export type Change = SubmissionDetail['change'];
export type Receipt = NonNullable<SubmissionDetail['receipt']>;
export type Method = DestinationSummary['method'];

export const productKinds = [
  'mcp-server',
  'ai-agent',
  'library',
  'cli',
  'developer-tool',
  'web-app',
  'saas',
  'api',
  'dataset',
  'plugin',
  'mobile-app',
  'desktop-app',
  'template',
  'other',
] as const;
export type ProductKind = (typeof productKinds)[number];

export const pricingModels = ['open-source', 'free', 'freemium', 'paid'] as const;
export type Pricing = (typeof pricingModels)[number];

export const kindLabel = (kind: ProductKind) => text(`kind.${kind}`);
export const pricingLabel = (pricing: Pricing) => text(`pricing.${pricing}`);

/** The registry and the name of the server, on an entry for a registry with its own publishing route. */
export function registryOf(change: Change): { api: string; name: string } | null {
  const registry = change.registry as { api?: unknown; name?: unknown } | null | undefined;
  if (!registry) return null;
  if (typeof registry.api !== 'string') return null;
  if (typeof registry.name !== 'string') return null;
  return { api: registry.api, name: registry.name };
}

// Names the first two lists that link to one, then how many more do.
export function linkedFromLabel(sources: readonly { name: string }[]) {
  const [first = '', second = ''] = sources.map((source) => source.name);
  if (sources.length === 1) return text('linkedFromOne', { first });
  if (sources.length === 2) return text('linkedFromTwo', { first, second });
  return text('linkedFromMore', { first, second, count: sources.length - 2 });
}

export const citedTimes = (count: number) => text('cited', { count });

// Where a person proposes a new destination for the catalog, with the steps and the validator to run.
export const catalogGuide = 'https://github.com/ever-co/pinler-catalog/tree/develop/destinations#proposing-a-change';

// A day the server names without a clock, `2026-12-06`, in the words the sentences are in.
export const dayInWords = (day: string) => inEnglish.moment(day, { dateStyle: 'medium', timeZone: 'UTC' });

const wholeNumber = (value: number) => inEnglish.number(value, { maximumFractionDigits: 0 });

export function siteFacts(metrics: DestinationSiteMetrics) {
  const facts: string[] = [];
  const { referringDomains, monthlyVisits } = metrics;
  if (referringDomains) facts.push(text('referringDomains', { value: wholeNumber(referringDomains.value), day: dayInWords(referringDomains.readAt) }));
  if (monthlyVisits) facts.push(text('monthlyVisits', { value: wholeNumber(monthlyVisits.value), day: dayInWords(monthlyVisits.readAt) }));
  if (!facts.length) facts.push(text('notMeasured', { site: metrics.site }));
  return facts.join(' ');
}

export const rankingGoals = ['fit', 'authority', 'reach'] as const;
export type RankingGoal = (typeof rankingGoals)[number];

export function goalOf(value: string): RankingGoal {
  return rankingGoals.find((goal) => goal === value) ?? 'fit';
}

export function measuredFor(goal: RankingGoal, metrics: DestinationSiteMetrics | null) {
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
  if (change > 0) return text('moreDomains', { count: wholeNumber(change) });
  if (change < 0) return text('fewerDomains', { count: wholeNumber(-change) });
  return text('sameDomains');
}

function beforeNote(site: string, before: SiteFigures, sentOn: string) {
  const day = dayInWords(sentOn);
  if (hasReading(before)) return text('beforeFirst', { site, day, facts: siteFacts({ site, ...before }) });
  return text('notMeasuredBeforeFirst', { site, day });
}

// The business as one line: its name, its address and its phone number.
export function businessLine(business: BusinessDetails) {
  const town = [business.city, business.postalCode].filter(Boolean).join(' ');
  const address = [business.street, town, business.region, business.country].filter(Boolean).join(', ');
  return text('businessLine', { name: business.name, address, phone: business.phone });
}

// What the last read of a listing page found, in one sentence: the parts it shows otherwise, when it differs.
export function listingState(listing: LocalListing) {
  if (listing.state !== 'differs') return text(`listing.${listing.state}`);
  const parts: string[] = [];
  if (listing.nameSeen === false) parts.push(text('partName'));
  if (listing.addressSeen === false) parts.push(text('partAddress'));
  if (listing.phoneSeen === false) parts.push(text('partPhone'));
  return text('listingDiffers', { parts: listWords(parts) });
}

// The referring domains of the product site at the start of the campaign and now, and how they changed between.
export function authorityNotes(view: CampaignAuthority) {
  const site = view.site ?? '';
  const day = view.startedAt ? dayInWords(view.startedAt.slice(0, 10)) : '';
  const first = view.points[0]?.referringDomains ?? null;
  const last = view.points.at(-1)?.referringDomains ?? null;
  if (!last) return [text('authorityUnmeasured', { site })];
  const now = text('authorityNow', { value: wholeNumber(last.value), read: dayInWords(last.readAt) });
  if (!first) return [text('authorityNotAtStart', { site, day }), now];
  const start = text('authorityAtStart', { site, day, value: wholeNumber(first.value), read: dayInWords(first.readAt) });
  if (first.runId === last.runId) return [start];
  const change = referringChange({ referringDomains: first, monthlyVisits: null }, { referringDomains: last, monthlyVisits: null });
  return change ? [start, now, change] : [start, now];
}

// The days and the values of the chart of referring domains, one place for each moment read.
export function authorityTrend(view: CampaignAuthority) {
  const days = view.points.map((point) => point.at.slice(0, 10));
  const values = view.points.map((point) => point.referringDomains?.value ?? null);
  return { days, values };
}

// What the listings changed on the product's own site, as read: its figures before the first entry went out, then its
// newest ones. A report states only these facts, since its reader cannot measure the site.
export function reportSiteNotes(own: OwnSiteFigures) {
  if (!hasReading(own.latest)) return [];
  const latest = siteFacts({ site: own.site, ...own.latest });
  const before = own.before;
  const sentOn = own.firstSentAt?.slice(0, 10);
  if (!before || !sentOn) return [text('beforeAny', { site: own.site, facts: latest })];
  const notes = [beforeNote(own.site, before, sentOn)];
  if (sameReadings(before, own.latest)) return notes;
  notes.push(text('now', { facts: latest }));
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
  if (!measured && !sent) return [text('notMeasuredYet', { site: own.site })];
  if (!measured) return [text('notMeasuredBefore', { site: own.site, day: sentOn ? dayInWords(sentOn) : '' })];
  const notes = reportSiteNotes(own);
  if (!before || !sentOn) return notes;
  if (sameReadings(before, own.latest)) notes.push(text('noReadingSince'));
  return notes;
}

/** The first letters of the first two words of a name, as the tile of its row shows it: "Awesome Menus" reads "AM". */
export function monogramOf(name: string) {
  const words = name.split(/[^\p{L}\p{N}]+/u).filter((word) => word.length > 0);
  return words
    .slice(0, 2)
    .map((word) => Array.from(word)[0] ?? '')
    .join('')
    .toLocaleUpperCase();
}

export function routeLabel(destination: Pick<DestinationSummary, 'kind' | 'method'>) {
  return text('route', { kind: text(`destination.${destination.kind}`), method: text(`method.${destination.method}`) });
}

export function displayDate(value: string | null | undefined) {
  if (!value) return text('unknown');
  const time = new Date(value);
  if (Number.isNaN(time.getTime())) return text('unknown');
  return inBrowserLanguage.moment(time, { dateStyle: 'medium' });
}

// The checklist names the rules page as its last line, so it can be offered as a link.
export function rulesLink(line: string) {
  if (!line.startsWith('Rules: ')) return null;
  return line.slice('Rules: '.length);
}

// Results first, then what is still moving, then what ended without a listing.
const reportRank: Record<SubmissionState, number> = {
  listed: 0,
  accepted: 1,
  sent: 2,
  needs_you: 3,
  sending: 4,
  uncertain: 5,
  approved: 6,
  draft: 7,
  declined: 8,
  removed: 9,
  failed: 10,
  skipped: 11,
  withdrawn: 12,
};

/** The token of a shared report link, as the server hands it out. */
export const reportShareShape = /^pssr_[A-Za-z0-9_-]{43}$/;

export function isReportShareToken(value: string) {
  return reportShareShape.test(value);
}

/** How long a new shared link works, in hours. */
export const shareLifetimes = [24, 168, 720] as const;
export const defaultShareLifetime = 168;

export function reportTitle(product: string | undefined) {
  if (!product) return text('reportTitle');
  return text('reportOf', { product });
}

// The token stays in the fragment, which browsers never send to a server.
export function reportShareLink(origin: string, projectId: string, token: string) {
  return `${origin}/shared/submissions/${encodeURIComponent(projectId)}#${token}`;
}

export function isListingBadgeId(value: string) {
  return /^plb_[A-Za-z0-9_-]{22}$/.test(value);
}

export function listingBadgeImagePath(badgeId: string) {
  return `/listed/${badgeId}/badge.svg`;
}

// What to paste in a README or a web page: the image, linked to the page that proves each listing.
export function listingBadgeCode(origin: string, badgeId: string) {
  const alt = text('badgeAlt');
  const page = `${origin}/listed/${badgeId}`;
  const image = origin + listingBadgeImagePath(badgeId);
  return {
    markdown: `[![${alt}](${image})](${page})`,
    html: `<a href="${page}"><img src="${image}" alt="${alt}" height="20"></a>`,
  };
}

export function listedOn(count: number) {
  if (count === 0) return text('notListedYet');
  return text('listedOn', { count });
}

// How many entries of a report stand in each state. States no entry is in are left out.
export function reportCounts(lines: readonly Pick<SubmissionReportLine, 'state'>[]) {
  const counts = new Map<SubmissionState, number>();
  for (const line of lines) counts.set(line.state, (counts.get(line.state) ?? 0) + 1);
  const states = [...counts.keys()].sort((a, b) => reportRank[a] - reportRank[b]);
  return states.map((state) => ({ state, count: counts.get(state) ?? 0 }));
}

const senders = ['agent', 'manual', 'connection'] as const;

// Who sent a report entry: the person, their agent, or Pinler through the GitHub connection.
export function sentByLabel(route: string | null) {
  if (!route) return text('notSent');
  const sender = senders.find((known) => known === route);
  if (!sender) return route;
  return text(`sender.${sender}`);
}

export const stateLabel = (state: SubmissionState) => text(`state.${state}`);

export function receiptLabel(receipt: Receipt, change: Change) {
  if (receipt.kind === 'pull-request') return text('receipt.pull-request', { number: receipt.number ?? '' });
  if (receipt.kind === 'issue') return text('receipt.issue', { number: receipt.number ?? '' });
  if (receipt.kind === 'form') return text('receipt.form');
  if (registryOf(change)) return text('registryListing');
  return text('listingPage');
}

// A form answered with a confirmation page. The listing page can still be recorded once the destination shows it.
export function awaitsListingPage(item: Pick<SubmissionDetail, 'state' | 'receipt'>) {
  return item.state === 'sent' && item.receipt?.kind === 'form';
}

export function addressLabel(method: Method) {
  if (method === 'github-issue') return text('address.github-issue');
  if (method === 'web-form' || method === 'agent-api') return text('address.web-form');
  if (method === 'registry-api') return text('address.registry-api');
  return text('address.github-pull-request');
}

// The API approves only an entry an agent or the person has a way to send, and the page offers the same choice.
export function canBeSent(change: Change) {
  if (change.method === 'github-pull-request') return Boolean(change.repository && change.base);
  if (change.method === 'github-issue') return Boolean(change.issue);
  if (change.method === 'web-form' || change.method === 'agent-api') return Boolean(change.form);
  if (change.method === 'registry-api') return registryOf(change) !== null;
  return false;
}

const hasEntry = (change: Change) => change.entry !== null && change.entry !== undefined;

// A Markdown list takes the rewritten text as its line and a registry as its description. Any other destination takes
// it as its own summary.
export function rewriteLabels(change: Change) {
  if (registryOf(change)) {
    return { title: text('rewriteDescription'), save: text('useDescription'), reset: text('toProfileSummary') };
  }
  if (hasEntry(change)) return { title: text('rewriteEntry'), save: text('useEntry'), reset: text('toGeneratedEntry') };
  return { title: text('writeSummary'), save: text('useSummary'), reset: text('toProfileSummary') };
}

// A destination that refuses generated text never gets the model's offer.
export function canWriteSummary(destination: Pick<DestinationSummary, 'generatedText'> | null | undefined) {
  if (!destination) return false;
  return destination.generatedText !== 'forbidden';
}

export function writtenSummaryNote(writerName: string, suggestion: Pick<SubmissionSummarySuggestion, 'summary' | 'maxLength'>) {
  return text('writtenNote', { writer: writerName, length: suggestion.summary.length, most: suggestion.maxLength });
}

// A field of a web form whose length the site publishes, with the words Pinler has for it.
export type FormText = NonNullable<NonNullable<Change['form']>['fields']>[number];

const formFieldTexts = {
  name: 'fieldName',
  tagline: 'fieldTagline',
  short: 'fieldShort',
  description: 'fieldDescription',
  feature: 'fieldFeature',
  story: 'fieldStory',
  priceText: 'fieldPrice',
  message: 'fieldMessage',
} as const;

export function formFieldLabel(name: FormText['name']) {
  return text(formFieldTexts[name]);
}

// The key of a found destination: its kind and its name in lower case.
export function foundKey(kind: FoundDestination['kind'], name: string) {
  return `${kind}:${name.toLowerCase()}`;
}

// The keys of the destinations a later weekly look saw for the first time; what the first look saw is not new.
export function newlyFound(destinations: readonly FoundDestination[]) {
  const fresh = destinations.filter((destination) => destination.isNew);
  return new Set(fresh.map((destination) => foundKey(destination.kind, destination.key)));
}

// What the fill helper says on the page of a form after filling none, one or more fields, up to the most it may fill.
export function fillSaid(most: number) {
  const said = [text('fillNone')];
  for (let count = 1; count <= most; count += 1) said.push(text('fillDone', { count }));
  return said;
}

type Waiting = { state: SubmissionState; destination?: { method: Method } | null; change: Change };

// The entries that wait for the person: approved entries of a web form, which Pinler never sends, and those that need an
// answer.
export function yourTurn<Item extends Waiting>(entries: readonly Item[]) {
  const byForm = (item: Item) => item.state === 'approved' && item.destination?.method === 'web-form';
  return entries.filter((item) => item.state === 'needs_you' || byForm(item));
}

// The page of the form of an entry, or nothing for an entry sent another way.
export function formAddressOf(item: Waiting) {
  return item.change.form?.url ?? null;
}

// How many of the checks the site needs are met, or that it is ready.
export function readinessCount(checks: readonly ReadinessCheck[]) {
  const needed = checks.filter((check) => check.needed);
  const met = needed.filter((check) => check.state === 'met').length;
  if (met === needed.length) return text('readinessAllMet');
  return text('readinessMet', { met, count: needed.length });
}

// What a check found; a page the site may do without says so when it is not there.
export function readinessStateWord(check: ReadinessCheck) {
  if (check.state === 'missing' && !check.needed) return text('readinessOptional');
  return text(`readinessState.${check.state}`);
}

// An address as a row shows it: without the scheme and without the last slash.
export function readinessShown(url: string) {
  return url.replace(/^(https?:\/\/|mailto:)/, '').replace(/\/$/, '');
}

// Words longer than their field takes; the entry lists the problem too.
export function formTextTooLong(field: FormText) {
  return field.text !== undefined && field.max !== undefined && field.text.length > field.max;
}

// How long the words are against what the field takes, or what the field takes when the person writes it there.
export function formTextCount(field: FormText) {
  const length = field.text?.length;
  if (length !== undefined && field.max) return text('lengthOf', { length, most: field.max });
  if (length !== undefined) return text('lengthAlone', { length });
  if (field.min && field.max) return text('lengthBetween', { least: field.min, most: field.max });
  if (field.max) return text('lengthUpTo', { most: field.max });
  if (field.min) return text('lengthAtLeast', { least: field.min });
  return '';
}

export function rewritePlaceholder(change: Change, profileSummary: string) {
  if (!hasEntry(change)) return profileSummary;
  return (change.entry ?? '').replace(/^\s*[-*+]\s+/, '');
}

// Where the prepared text goes: a line of a list file, a new file in a repository, or server.json for a registry server.
export function fileLocation(change: Change) {
  const parts = [registryOf(change)?.name ?? change.repository, change.file];
  if (change.line !== null && change.line !== undefined) parts.push(text('line', { line: change.line }));
  return parts.filter(Boolean).join(' · ');
}

export const editableStates: readonly SubmissionState[] = ['draft', 'approved'];
export const followedStates: readonly SubmissionState[] = ['sent', 'needs_you'];

export function followsThread(receipt: Receipt) {
  return receipt.kind === 'pull-request' || receipt.kind === 'issue';
}

// A listing stays followed while it shows the product, so a removal shows. A confirmation page is not followed.
export function checkableStates(receipt: Receipt): readonly SubmissionState[] {
  if (receipt.kind === 'listing') return ['sent', 'listed'];
  if (followsThread(receipt)) return followedStates;
  return [];
}

type Events = readonly Pick<SubmissionEvent, 'kind' | 'detail'>[];

// The latest check that moved the entry says why, and where on GitHub to answer.
export function latestCheck(events: Events) {
  const event = events.find((item) => item.kind === 'checked');
  if (!event) return null;
  const reason = typeof event.detail.reason === 'string' ? event.detail.reason : null;
  const url = typeof event.detail.url === 'string' ? event.detail.url : null;
  return { reason, url };
}

export type SearchState = 'seen' | 'not-seen' | 'unreadable';
const searchStates: readonly string[] = ['seen', 'not-seen', 'unreadable'];
const preparedKinds = ['prepared', 'edited', 'refreshed', 'changed'];

// What the destination's own search showed the last time Pinler prepared the entry.
export function latestSearch(events: Events) {
  const event = events.find((item) => preparedKinds.includes(item.kind));
  const search = event?.detail.search as { url?: unknown; state?: unknown } | undefined;
  if (!search) return null;
  if (typeof search.url !== 'string') return null;
  if (typeof search.state !== 'string') return null;
  if (!searchStates.includes(search.state)) return null;
  return { url: search.url, state: search.state as SearchState };
}

// A search that shows the product is already a problem on the entry, so that outcome gets only the link.
export function searchNote(state: SearchState, destination: string) {
  if (state === 'not-seen') return text('searchNotSeen', { destination });
  if (state === 'unreadable') return text('searchUnreadable', { destination });
  return null;
}

export interface ListingLink {
  href: string;
  rel: string[];
}

const linkKinds = ['checked', 'linked'];

// The link the listing page gave the product at the last check that read one. Null means the page had no link.
export function latestLink(events: Events): { link: ListingLink | null } | null {
  const event = events.find((item) => linkKinds.includes(item.kind) && 'link' in item.detail);
  if (!event) return null;
  const link = event.detail.link as { href?: unknown; rel?: unknown } | null;
  if (link === null) return { link: null };
  if (typeof link.href !== 'string') return null;
  if (!Array.isArray(link.rel)) return null;
  const rel = link.rel.filter((word): word is string => typeof word === 'string');
  return { link: { href: link.href, rel } };
}

const unfollowedWords = ['nofollow', 'ugc', 'sponsored'];

// Search engines count a link the page lets them follow. The rel words name the ones they may skip.
export function linkNote(link: ListingLink | null) {
  if (!link) return text('noLink');
  const marks = link.rel.filter((word) => unfollowedWords.includes(word));
  if (!marks.length) return text('linkFollowed');
  const [first = '', ...rest] = marks;
  const named = rest.reduce((words, word) => text('and', { first: words, second: word }), first);
  return text('linkMarked', { marks: named });
}

// Whether the listing page let search engines index it at the last check that read it. Null when no check did.
export function latestIndexing(events: Events) {
  const event = events.find((item) => linkKinds.includes(item.kind) && typeof item.detail.indexable === 'boolean');
  if (!event) return null;
  return event.detail.indexable as boolean;
}

// Only a page that asks search engines to leave it out is worth a line.
export function indexNote(indexable: boolean | null) {
  if (indexable !== false) return null;
  return text('notIndexed');
}

function reportLinkFact(link: SubmissionReportLine['link'] | null) {
  if (!link) return null;
  if (!link.found) return text('noLinkFound');
  if (link.followed) return text('linkFollowedShort');
  return text('linkNotFollowed');
}

// What the last check read on a live listing's page, kept short enough for a table cell.
export function listingFacts(line: { link: SubmissionReportLine['link'] | null; indexable: boolean | null }) {
  const facts: string[] = [];
  const link = reportLinkFact(line.link);
  if (link) facts.push(link);
  if (line.indexable === false) facts.push(text('hiddenFromSearch'));
  return facts;
}

export function sentAt(item: Pick<SubmissionDetail, 'events' | 'updatedAt'>) {
  const sent = item.events.find((event) => event.kind === 'sent');
  return sent?.createdAt ?? item.updatedAt;
}

export const withdrawableStates: readonly SubmissionState[] = ['draft', 'approved', 'needs_you', 'uncertain'];

export type CampaignPace = NonNullable<SubmissionCampaign['pace']>['per'];
export type DueStep = NonNullable<CampaignTarget['next']>;

/** The windows a campaign counts its pace in. */
export const campaignPaces: readonly CampaignPace[] = ['day', 'week'];

export function paceOf(value: string): CampaignPace {
  if (value === 'week') return 'week';
  return 'day';
}

export function paceSummary(pace: NonNullable<SubmissionCampaign['pace']>) {
  const entries = text('entries', { count: pace.count });
  return text('paceSummary', { entries, per: text(`pace.${pace.per}`), sent: pace.sent, window: text(`window.${pace.per}`) });
}

export const nextStep = (step: DueStep) => text(`step.${step}`);

// Says why nothing is due, so an empty list never reads as a finished campaign.
export function dueNote(view: SubmissionCampaign) {
  if (!view.campaign || !view.pace) return null;
  if (view.campaign.paused) return text('paused');
  if (view.due.length) return null;
  const waiting = view.targets.some((target) => target.next !== null);
  if (!waiting) return text('nothingDue');
  return text('paceReached', { window: text(`window.${view.pace.per}`) });
}

export function targetStatus(target: Pick<CampaignTarget, 'destination' | 'state' | 'submission'>) {
  if (!target.destination) return text('notInCatalog');
  if (target.state === 'proposed') return text('target.proposed');
  if (target.state === 'dropped') return text('target.dropped');
  if (target.submission) return text('approvedEntry', { state: stateLabel(target.submission.state) });
  return text('target.approved');
}

// The API suggests other destinations only once a destination removed or declined the entry.
export const replaceableStates: readonly SubmissionState[] = ['declined', 'removed'];

/** The entries that ended, for which nothing is left to choose. */
export const closedStates: readonly SubmissionState[] = ['declined', 'failed', 'skipped', 'withdrawn', 'removed'];

// Pinler opens pull requests only, on lists that allow it. Other entries go out from the person's agent or by hand.
export function pinlerSends(item: { destination?: Pick<DestinationSummary, 'automation' | 'method'> | null }) {
  const automatic = item.destination?.automation === 'automatic';
  return automatic && item.destination?.method === 'github-pull-request';
}

/** Whether the entry can be approved and sent at all: a destination that takes entries, by a way the page offers. */
export function takesSubmissions(item: Pick<SubmissionDetail, 'destination' | 'change'>) {
  if (!item.destination) return false;
  if (item.destination.automation === 'closed') return false;
  if (item.destination.method === 'none') return false;
  return canBeSent(item.change);
}

export function checklistTitle(state: SubmissionState) {
  if (editableStates.includes(state)) return text('beforeYouSend');
  return text('destinationChecklist');
}

// How a live listing links to the product, in the words of the file: with a link search engines follow, one they may
// skip, or none.
function linkCell(link: SubmissionReportLine['link']) {
  if (!link) return null;
  if (!link.found) return 'none';
  if (link.followed) return 'followed';
  return 'not followed';
}

function yesOrNo(value: boolean | null) {
  if (value === null) return null;
  if (value) return 'yes';
  return 'no';
}

/** The columns of the report file. Programs read them, so they stay as they are in every language. */
const reportColumns = [
  'destination',
  'destination_kind',
  'method',
  'state',
  'sent_by',
  'address',
  'prepared_at',
  'first_sent_at',
  'state_since',
  'last_checked_at',
  'destination_id',
  'submission_id',
  'link_to_product',
  'page_indexable',
] as const;

/** The rows of the report file: one line per entry, with the destination id when the catalog lost its name. */
export function reportRows(lines: readonly SubmissionReportLine[]) {
  const rows: CsvRow[] = [reportColumns];
  for (const line of lines) {
    rows.push([
      line.destination ?? line.destinationId,
      line.destinationKind,
      line.method,
      line.state.replaceAll('_', ' '),
      line.route,
      line.address,
      line.preparedAt,
      line.sentAt,
      line.stateSince,
      line.lastCheckedAt,
      line.destinationId,
      line.submissionId,
      linkCell(line.link),
      yesOrNo(line.indexable),
    ]);
  }
  return rows;
}
