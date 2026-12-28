// SPDX-License-Identifier: Apache-2.0
import type { CampaignAuthority, CampaignTarget, FoundDestination, SubmissionCampaign, SubmissionEvent, SubmissionReportLine } from '@ever-pinler/runtime-api-client/api';
import { beforeAll, expect, test } from 'vitest';
import {
  authorityNotes,
  businessLine,
  authorityTrend,
  awaitsListingPage,
  canBeSent,
  canWriteSummary,
  monogramOf,
  type Change,
  type Method,
  type SubmissionState,
  checkableStates,
  citedTimes,
  dueNote,
  fillSaid,
  formAddressOf,
  listingState,
  fileLocation,
  formFieldLabel,
  foundKey,
  formTextCount,
  formTextTooLong,
  goalOf,
  indexNote,
  isListingBadgeId,
  isReportShareToken,
  latestIndexing,
  latestLink,
  latestSearch,
  linkedFromLabel,
  linkNote,
  listedOn,
  listingBadgeCode,
  listingFacts,
  measuredFor,
  newlyFound,
  ownSiteNotes,
  yourTurn,
  paceOf,
  paceSummary,
  pinlerSends,
  receiptLabel,
  replaceableStates,
  reportCounts,
  reportRows,
  reportShareLink,
  reportTitle,
  reportSiteNotes,
  rewriteLabels,
  rewritePlaceholder,
  searchNote,
  sentByLabel,
  siteFacts,
  targetStatus,
  writtenSummaryNote,
} from './labels.ts';
import { submissionsTexts } from './texts/texts.ts';

beforeAll(() => submissionsTexts.load());

const pullRequest: Change = {
  method: 'github-pull-request',
  repository: 'example-org/awesome-example',
  base: { branch: 'main', sha: 'blob-1' },
  file: 'README.md',
  entry: '- [Pg Bridge](https://github.com/example-org/pg-bridge) - Query PostgreSQL.',
  line: 6,
  before: null,
  after: null,
  section: 'Databases',
  content: null,
  pullRequest: { title: 'Add Pg Bridge', body: 'Adds it.' },
  checklist: [],
};
const server: Change = {
  ...pullRequest,
  method: 'registry-api',
  repository: null,
  line: null,
  section: null,
  file: 'server.json',
  entry: 'Query PostgreSQL.',
  content: '{}',
  registry: { api: 'mcp-registry', name: 'io.github.example-org/pg-bridge' },
};
delete server.base;
delete server.pullRequest;

const event = (kind: string, detail: Record<string, unknown>, state: SubmissionEvent['state'] = 'draft') => ({
  id: kind,
  kind,
  state,
  detail,
  createdAt: '2026-12-08T09:00:00Z',
  submissionId: 'entry-1',
});

test('an entry is offered for approval only when it has a way to be sent', () => {
  expect(canBeSent(pullRequest)).toBe(true);
  expect(canBeSent({ ...pullRequest, base: undefined })).toBe(false);
  expect(canBeSent({ ...pullRequest, method: 'registry-api', repository: null, base: undefined })).toBe(false);
  expect(canBeSent(server)).toBe(true);
  expect(canBeSent({ ...pullRequest, method: 'none' })).toBe(false);
  const issue = { repository: 'example-org/servers', title: 'Add Pg Bridge', body: 'Query PostgreSQL.' };
  expect(canBeSent({ ...pullRequest, method: 'github-issue', issue })).toBe(true);
  expect(canBeSent({ ...pullRequest, method: 'github-issue' })).toBe(false);
  expect(canBeSent({ ...pullRequest, method: 'web-form', form: { url: 'https://directory.example.com/submit' } })).toBe(true);
});

test('a list entry is rewritten as its line, a registry entry as its description, any other as its own summary', () => {
  const profileSummary = 'Query PostgreSQL from any MCP client.';
  expect(rewriteLabels(pullRequest).save).toBe('Use this entry');
  expect(rewritePlaceholder(pullRequest, profileSummary)).toBe('[Pg Bridge](https://github.com/example-org/pg-bridge) - Query PostgreSQL.');
  const entryFile = { ...pullRequest, file: 'entries/pg-bridge.json', entry: null, line: null, content: '{}' };
  expect(rewriteLabels(entryFile)).toEqual({
    title: 'Write a summary for this destination',
    save: 'Use this summary',
    reset: 'Return to the profile summary',
  });
  expect(rewritePlaceholder(entryFile, profileSummary)).toBe(profileSummary);
  expect(rewriteLabels(server)).toEqual({
    title: 'Rewrite the description',
    save: 'Use this description',
    reset: 'Return to the profile summary',
  });
  expect(rewritePlaceholder(server, profileSummary)).toBe('Query PostgreSQL.');
});

test('a connected model is offered only where the destination takes generated text', () => {
  expect(canWriteSummary(null)).toBe(false);
  expect(canWriteSummary({ generatedText: 'allowed' })).toBe(true);
  expect(canWriteSummary({ generatedText: 'disclose' })).toBe(true);
  expect(canWriteSummary({ generatedText: 'forbidden' })).toBe(false);
  const suggestion = { summary: 'Runs read-only SQL for agents.', maxLength: 80 };
  expect(writtenSummaryNote('Claude', suggestion)).toBe(
    'Claude wrote this from your product profile, 30 of 80 characters. Read it before you use it.',
  );
});

test('a cited site says how often answers cited it', () => {
  expect(citedTimes(1)).toBe('cited once');
  expect(citedTimes(4)).toBe('cited 4 times');
});

test('a linked list names the lists that link to it, two at most', () => {
  const source = (name: string) => ({ id: `github:example-org/${name}`, name });
  expect(linkedFromLabel([source('Awesome Research')])).toBe('linked from Awesome Research');
  expect(linkedFromLabel([source('Awesome Research'), source('Awesome Tools')])).toBe('linked from Awesome Research and Awesome Tools');
  expect(linkedFromLabel(['Awesome Research', 'Awesome Tools', 'Awesome Data', 'Awesome Graphs'].map(source))).toBe(
    'linked from Awesome Research, Awesome Tools and 2 more',
  );
});

test('a measured site reads its figures with the day each was read', () => {
  const reading = (value: number, readAt: string) => ({ value, readAt, runId: 'run-1' });
  const site = { site: 'tools.example.com', referringDomains: null, monthlyVisits: null };
  expect(siteFacts(site)).toBe('tools.example.com is not measured yet.');
  expect(siteFacts({ ...site, referringDomains: reading(1204, '2026-12-06'), monthlyVisits: reading(3400.5, '2026-12-05') })).toBe(
    '1,204 referring domains, read Dec 6, 2026. About 3,401 visits a month, read Dec 5, 2026.',
  );
  expect(siteFacts({ ...site, monthlyVisits: reading(12, '2026-12-05') })).toBe('About 12 visits a month, read Dec 5, 2026.');
});

test('a ranking goal falls back to fit and knows which figure it needs', () => {
  expect(goalOf('reach')).toBe('reach');
  expect(goalOf('popularity')).toBe('fit');
  const metrics = { site: 'tools.example.com', referringDomains: { value: 4, readAt: '2026-12-08', runId: 'run-1' }, monthlyVisits: null };
  expect(measuredFor('authority', metrics)).toBe(true);
  expect(measuredFor('reach', metrics)).toBe(false);
  expect(measuredFor('reach', null)).toBe(false);
  expect(measuredFor('fit', null)).toBe(true);
});

test('a campaign says its pace and why nothing is due', () => {
  expect(paceSummary({ count: 3, per: 'day', sent: 1, remaining: 2 })).toBe('Up to 3 entries a day. 1 sent in the last 24 hours.');
  expect(paceSummary({ count: 1, per: 'week', sent: 0, remaining: 1 })).toBe('Up to 1 entry a week. 0 sent in the last 7 days.');
  expect(paceOf('week')).toBe('week');
  expect(paceOf('month')).toBe('day');
  const destination = {
    id: 'directory:alpha',
    name: 'Alpha',
    accepts: [],
    automation: 'prepared',
    cost: 'free',
    generatedText: 'allowed',
    kind: 'directory',
    method: 'web-form',
    stale: false,
    topics: [],
    url: 'https://alpha.example.com',
  } as const;
  const target = (state: CampaignTarget['state'], next: CampaignTarget['next'], submission: CampaignTarget['submission'] = null): CampaignTarget => ({
    destinationId: destination.id,
    destination: { ...destination, accepts: [], topics: [] },
    state,
    position: 1,
    decidedAt: null,
    submission,
    next,
  });
  const campaign = { goal: 'fit', size: 25, paceCount: 2, pacePer: 'day', paused: false, createdAt: '2026-12-01T09:00:00Z', updatedAt: '2026-12-01T09:00:00Z' } as const;
  const pace = { count: 2, per: 'day', sent: 2, remaining: 0 } as const;
  const view = (targets: CampaignTarget[], due: CampaignTarget[], settings: SubmissionCampaign['campaign'] = campaign): SubmissionCampaign => ({
    campaign: settings,
    targets,
    pace,
    due,
  });
  expect(dueNote({ campaign: null, targets: [], pace: null, due: [] })).toBe(null);
  expect(dueNote(view([target('approved', 'prepare')], [target('approved', 'prepare')]))).toBe(null);
  expect(dueNote(view([target('approved', 'prepare')], []))).toMatch(/^The pace is reached for the last 24 hours./);
  expect(dueNote(view([target('proposed', null)], []))).toMatch(/^Nothing is due. Approve targets/);
  expect(dueNote(view([target('approved', 'prepare')], [], { ...campaign, paused: true }))).toMatch(/paused/);
  expect(targetStatus(target('proposed', null))).toBe('Proposed');
  expect(targetStatus(target('approved', 'approve', { id: 'b', state: 'needs_you' }))).toBe('Approved, entry needs you');
  expect(targetStatus({ ...target('approved', null), destination: null })).toBe('No longer in the catalog');
});

test('the prepared file says where it goes', () => {
  expect(fileLocation(pullRequest)).toBe('example-org/awesome-example · README.md · line 6');
  expect(fileLocation({ ...pullRequest, file: 'servers/pg-bridge.json', line: null })).toBe('example-org/awesome-example · servers/pg-bridge.json');
  expect(fileLocation(server)).toBe('io.github.example-org/pg-bridge · server.json');
});

test('a listing is followed while it shows the product, a confirmation page never', () => {
  const listing = { kind: 'listing', url: 'https://registry.example.com/v0.1/servers/x/versions/latest' };
  expect(checkableStates(listing)).toEqual(['sent', 'listed']);
  expect(checkableStates({ kind: 'pull-request', url: 'https://github.com/a/b/pull/1', number: 1 })).toEqual(['sent', 'needs_you']);
  expect(checkableStates({ kind: 'listing', url: 'https://directory.example.com/tools/pg-bridge' })).toEqual(['sent', 'listed']);
  expect(checkableStates({ kind: 'form', url: 'https://forms.example.org/thanks/pg-bridge' })).toEqual([]);
});

test('other destinations are offered only once a destination removed or declined the entry', () => {
  expect(replaceableStates).toEqual(['declined', 'removed']);
});

test('a recorded address is named for what it is, and a confirmation leaves room for the listing page', () => {
  const form = { ...pullRequest, method: 'web-form', repository: null, base: undefined, form: { url: 'https://directory.example.com/submit' } };
  const page = { kind: 'listing', url: 'https://directory.example.com/tools/pg-bridge' };
  const confirmation = { kind: 'form', url: 'https://forms.example.org/thanks/pg-bridge' };
  expect(receiptLabel(page, form)).toBe('Listing page');
  expect(receiptLabel(confirmation, form)).toBe('Confirmation page');
  expect(receiptLabel({ kind: 'listing', url: 'https://registry.example.com/v0.1/servers/x/versions/latest' }, server)).toBe('Registry listing');
  expect(receiptLabel({ kind: 'pull-request', url: 'https://github.com/a/b/pull/7', number: 7 }, pullRequest)).toBe('Pull request #7');
  expect(awaitsListingPage({ state: 'sent', receipt: confirmation })).toBe(true);
  expect(awaitsListingPage({ state: 'sent', receipt: page })).toBe(false);
  expect(awaitsListingPage({ state: 'withdrawn', receipt: confirmation })).toBe(false);
});

test('the draft says what the destination search showed when the entry was last prepared', () => {
  const url = 'https://directory.example.com/search?q=Pg%20Bridge';
  const events = [
    event('approved', {}),
    event('refreshed', { contentHash: 'a', search: { url, state: 'unreadable' } }),
    event('prepared', { contentHash: 'a', search: { url, state: 'not-seen' } }),
  ];
  expect(latestSearch(events)).toEqual({ url, state: 'unreadable' });
  expect(latestSearch([event('prepared', { contentHash: 'a' })])).toBe(null);
  expect(latestSearch([event('prepared', { search: { url, state: 'found' } })])).toBe(null);
  expect(searchNote('not-seen', 'Search Example')).toBe('Pinler searched Search Example and found no listing for this product.');
  expect(searchNote('unreadable', 'Search Example')).toBe(
    'Pinler could not read the search of Search Example. Check it before you send the entry.',
  );
  // A match is already listed as a problem, so only its link shows.
  expect(searchNote('seen', 'Search Example')).toBe(null);
});

test('a listing badge links its image to the page that proves the listings', () => {
  const badgeId = `plb_${'b'.repeat(22)}`;
  expect(isListingBadgeId(badgeId)).toBe(true);
  expect(isListingBadgeId(`${badgeId}/../x`)).toBe(false);
  expect(isListingBadgeId(`pssr_${'b'.repeat(22)}`)).toBe(false);
  const page = `https://app.example.com/listed/${badgeId}`;
  expect(listingBadgeCode('https://app.example.com', badgeId)).toEqual({
    markdown: `[![Sites that list this product](${page}/badge.svg)](${page})`,
    html: `<a href="${page}"><img src="${page}/badge.svg" alt="Sites that list this product" height="20"></a>`,
  });
  expect([0, 1, 12].map(listedOn)).toEqual(['Not listed on any site yet.', 'Listed on 1 site.', 'Listed on 12 sites.']);
});

test('a report link carries its token in the fragment only', () => {
  const token = `pssr_${'b'.repeat(43)}`;
  expect(isReportShareToken(token)).toBe(true);
  expect(isReportShareToken(`pshr_${'b'.repeat(43)}`)).toBe(false);
  expect(isReportShareToken(`${token}c`)).toBe(false);
  expect(reportShareLink('https://app.example.com', 'project-1', token)).toBe(`https://app.example.com/shared/submissions/project-1#${token}`);
});

const reading = (value: number, readAt: string, runId: string) => ({ value, readAt, runId });
const site = 'pg-bridge.example.com';
const none = { referringDomains: null, monthlyVisits: null };
const sentOn = '2026-11-28T09:00:00.000Z';

test('the product site compares its figures before the first entry went out with its newest ones', () => {
  const start = { referringDomains: reading(12, '2026-11-08', 'run-1'), monthlyVisits: reading(100, '2026-11-13', 'run-2') };
  expect(ownSiteNotes({ site, firstSentAt: null, before: null, latest: none })).toEqual([
    'pg-bridge.example.com is not measured yet. Measure it before the first entry goes out to see what the listings change.',
  ]);
  expect(ownSiteNotes({ site, firstSentAt: null, before: null, latest: start })).toEqual([
    'pg-bridge.example.com before any entry went out: 12 referring domains, read Nov 8, 2026. About 100 visits a month, read Nov 13, 2026.',
  ]);
  expect(ownSiteNotes({ site, firstSentAt: sentOn, before: none, latest: none })).toEqual([
    'pg-bridge.example.com was not measured before the first entry went out on Nov 28, 2026. Measure it now to follow it from here.',
  ]);
  expect(ownSiteNotes({ site, firstSentAt: sentOn, before: start, latest: start })).toEqual([
    'pg-bridge.example.com before the first entry went out on Nov 28, 2026: 12 referring domains, read Nov 8, 2026. About 100 visits a month, read Nov 13, 2026.',
    'No reading since then. Measure again to compare.',
  ]);
  const grown = { ...start, referringDomains: reading(30, '2026-12-06', 'run-3') };
  expect(ownSiteNotes({ site, firstSentAt: sentOn, before: start, latest: grown })).toEqual([
    'pg-bridge.example.com before the first entry went out on Nov 28, 2026: 12 referring domains, read Nov 8, 2026. About 100 visits a month, read Nov 13, 2026.',
    'Now: 30 referring domains, read Dec 6, 2026. About 100 visits a month, read Nov 13, 2026.',
    '18 more referring domains than before.',
  ]);
  const shrunk = { ...start, referringDomains: reading(9, '2026-12-06', 'run-4') };
  expect(ownSiteNotes({ site, firstSentAt: sentOn, before: start, latest: shrunk }).at(-1)).toBe('3 fewer referring domains than before.');
  const later = { referringDomains: reading(30, '2026-12-06', 'run-3'), monthlyVisits: null };
  expect(ownSiteNotes({ site, firstSentAt: sentOn, before: none, latest: later })).toEqual([
    'pg-bridge.example.com was not measured before the first entry went out on Nov 28, 2026.',
    'Now: 30 referring domains, read Dec 6, 2026.',
  ]);
});

test('a report states the product site figures as read, without asking its reader to measure', () => {
  const start = { referringDomains: reading(12, '2026-11-08', 'run-1'), monthlyVisits: null };
  expect(reportSiteNotes({ site, firstSentAt: null, before: null, latest: none })).toEqual([]);
  expect(reportSiteNotes({ site, firstSentAt: sentOn, before: none, latest: none })).toEqual([]);
  expect(reportSiteNotes({ site, firstSentAt: null, before: null, latest: start })).toEqual([
    'pg-bridge.example.com before any entry went out: 12 referring domains, read Nov 8, 2026.',
  ]);
  expect(reportSiteNotes({ site, firstSentAt: sentOn, before: start, latest: start })).toEqual([
    'pg-bridge.example.com before the first entry went out on Nov 28, 2026: 12 referring domains, read Nov 8, 2026.',
  ]);
  const grown = { ...start, referringDomains: reading(30, '2026-12-06', 'run-3') };
  expect(reportSiteNotes({ site, firstSentAt: sentOn, before: start, latest: grown })).toEqual([
    'pg-bridge.example.com before the first entry went out on Nov 28, 2026: 12 referring domains, read Nov 8, 2026.',
    'Now: 30 referring domains, read Dec 6, 2026.',
    '18 more referring domains than before.',
  ]);
});

test('a listed entry says whether its listing links to the product and whether that link is followed', () => {
  const website = 'https://pg-bridge.example.com';
  const events = [
    event('checked', { from: 'listed', reason: 'missing', url: 'https://directory.example.com/pg-bridge' }, 'listed'),
    event('linked', { url: 'https://directory.example.com/pg-bridge', link: { href: website, rel: ['nofollow', 'noopener'] } }, 'listed'),
    event('checked', { from: 'sent', reason: 'shown', link: { href: website, rel: [] } }, 'listed'),
  ];
  expect(latestLink(events)).toEqual({ link: { href: website, rel: ['nofollow', 'noopener'] } });
  expect(latestLink([event('linked', { link: null }, 'listed')])).toEqual({ link: null });
  // A check before links were read says nothing.
  expect(latestLink([event('checked', { from: 'sent', reason: 'shown' }, 'listed')])).toBe(null);
  expect(latestLink([event('linked', { link: { href: website } }, 'listed')])).toBe(null);
  expect(linkNote(null)).toBe('The listing page has no link to your website or repository.');
  expect(linkNote({ href: website, rel: ['noopener'] })).toBe('The listing links to your product, and search engines can follow that link.');
  expect(linkNote({ href: website, rel: ['ugc', 'nofollow'] })).toBe(
    'The listing links to your product, marked ugc and nofollow, so search engines may not count it.',
  );
});

test('a listed entry says when its listing page asks search engines not to index it', () => {
  const events = [event('linked', { link: null, indexable: false }, 'listed'), event('checked', { from: 'sent', reason: 'shown', indexable: true }, 'listed')];
  expect(latestIndexing(events)).toBe(false);
  // A check before the permission was read says nothing.
  expect(latestIndexing([event('checked', { from: 'sent', reason: 'shown', link: null }, 'listed')])).toBe(null);
  expect(indexNote(false)).toBe('The listing page asks search engines not to index it, so search results will not show it.');
  expect(indexNote(true)).toBe(null);
  expect(indexNote(null)).toBe(null);
});

test('the printable report counts its entries by state, results first', () => {
  const lines = (['sent', 'listed', 'declined', 'listed', 'needs_you'] as const).map((state) => ({ state }));
  expect(reportCounts(lines)).toEqual([
    { state: 'listed', count: 2 },
    { state: 'sent', count: 1 },
    { state: 'needs_you', count: 1 },
    { state: 'declined', count: 1 },
  ]);
  expect(reportCounts([])).toEqual([]);
});

test('the report sums up what the last check read on a live listing', () => {
  const link = (followed: boolean, found = true) => ({ found, href: 'https://pg-bridge.example.com', rel: [], followed });
  expect(listingFacts({ link: null, indexable: null })).toEqual([]);
  expect(listingFacts({ link: link(true), indexable: true })).toEqual(['Link followed']);
  expect(listingFacts({ link: link(false), indexable: null })).toEqual(['Link not followed']);
  expect(listingFacts({ link: link(false, false), indexable: false })).toEqual(['No link found', 'Page hidden from search']);
});

test('the printable report names who sent each entry', () => {
  expect(['agent', 'manual', 'connection', null].map(sentByLabel)).toEqual(['Your agent', 'You', 'Pinler', 'Not sent']);
});

test('Pinler offers to send only to a list that lets it', () => {
  const destination = { method: 'github-pull-request', automation: 'automatic' } as const;
  expect(pinlerSends({ destination })).toBe(true);
  expect(pinlerSends({ destination: { ...destination, automation: 'prepared' } })).toBe(false);
  expect(pinlerSends({ destination: null })).toBe(false);
  expect(pinlerSends({ destination: { ...destination, method: 'registry-api' } })).toBe(false);
});

test('the report is named after the product once its profile is read', () => {
  expect(reportTitle(undefined)).toBe('Submissions report');
  expect(reportTitle('Harbor Menu')).toBe('Harbor Menu submissions report');
});

const reportLine: SubmissionReportLine = {
  submissionId: 'entry-1',
  destinationId: 'directory:example',
  destination: 'Example Directory',
  destinationKind: 'directory',
  method: 'web-form',
  state: 'needs_you',
  route: 'agent',
  address: 'https://directory.example.com/tools/pg-bridge',
  preparedAt: '2026-12-08T09:00:00.000Z',
  sentAt: '2026-12-08T09:02:00.000Z',
  stateSince: '2026-12-08T09:30:00.000Z',
  lastCheckedAt: null,
  link: null,
  indexable: null,
};

test('the results report has one line per entry, with the destination id when the catalog lost its name', () => {
  const gone: SubmissionReportLine = {
    ...reportLine,
    submissionId: 'entry-2',
    destinationId: 'directory:gone',
    destination: null,
    destinationKind: null,
    method: null,
    state: 'draft',
    route: null,
    address: null,
    sentAt: null,
    stateSince: null,
  };
  const [header, first, second] = reportRows([reportLine, gone]);
  expect(header).toEqual([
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
  ]);
  expect(first).toEqual([
    'Example Directory',
    'directory',
    'web-form',
    'needs you',
    'agent',
    'https://directory.example.com/tools/pg-bridge',
    '2026-12-08T09:00:00.000Z',
    '2026-12-08T09:02:00.000Z',
    '2026-12-08T09:30:00.000Z',
    null,
    'directory:example',
    'entry-1',
    null,
    null,
  ]);
  expect(second).toEqual([
    'directory:gone',
    null,
    null,
    'draft',
    null,
    null,
    '2026-12-08T09:00:00.000Z',
    null,
    null,
    null,
    'directory:gone',
    'entry-2',
    null,
    null,
  ]);
});

test('the results report says how each live listing links to the product and whether its page may be indexed', () => {
  const href = 'https://pgbridge.example.com';
  const readings: [SubmissionReportLine['link'], boolean | null, (string | null)[]][] = [
    [{ found: true, href, rel: ['noopener'], followed: true }, true, ['followed', 'yes']],
    [{ found: true, href, rel: ['nofollow', 'noopener'], followed: false }, true, ['not followed', 'yes']],
    [{ found: false, href: null, rel: [], followed: false }, false, ['none', 'no']],
    [null, null, [null, null]],
  ];
  for (const [link, indexable, cells] of readings) {
    const line = { ...reportLine, state: 'listed' as const, link, indexable };
    const [, row = []] = reportRows([line]);
    expect(row.slice(-3)).toEqual(['entry-1', ...cells]);
  }
});

test('a field of a form says how long its words are against what the field takes', () => {
  expect(formTextCount({ name: 'tagline', text: 'Menus as JSON.', max: 60 })).toBe('14 of 60 characters');
  expect(formTextCount({ name: 'name', text: 'Harbor Menu' })).toBe('11 characters');
  expect(formTextCount({ name: 'story', min: 50, max: 400 })).toBe('50 to 400 characters');
  expect(formTextCount({ name: 'feature', max: 200 })).toBe('Up to 200 characters');
  expect(formTextCount({ name: 'story', min: 50 })).toBe('At least 50 characters');
  expect(formFieldLabel('priceText')).toBe('Price');
  expect(formFieldLabel('short')).toBe('Short description');
  expect(formTextTooLong({ name: 'tagline', text: 'Menus as JSON.', max: 10 })).toBe(true);
  expect(formTextTooLong({ name: 'story', min: 50 })).toBe(false);
});

test('a destination found by a later weekly look is new, whatever the case of its name', () => {
  const found = (kind: FoundDestination['kind'], key: string, isNew: boolean): FoundDestination => ({
    kind,
    key,
    url: `https://${key}`,
    mentions: 1,
    firstSeenAt: '2026-12-15T06:00:00Z',
    lastSeenAt: '2026-12-15T06:00:00Z',
    isNew,
  });
  const fresh = newlyFound([found('site', 'menus.example.com', true), found('list', 'menu-lists/awesome-coffee', false)]);
  expect(fresh.has(foundKey('site', 'Menus.example.com'))).toBe(true);
  expect(fresh.has(foundKey('list', 'menu-lists/awesome-coffee'))).toBe(false);
  expect(fresh.has(foundKey('list', 'menus.example.com'))).toBe(false);
});

test('the fill helper says how many fields it filled, from none to the most it may fill', () => {
  expect(fillSaid(2)).toEqual([
    'Pinler found no field it recognises on this page. Copy the words from the entry page instead.',
    'Pinler filled 1 field. Check it, then send the form yourself.',
    'Pinler filled 2 fields. Check each one, then send the form yourself.',
  ]);
});

test('an approved web form entry and an entry that needs an answer wait for the person, the rest do not', () => {
  const form = { url: 'https://directory.example.com/submit' };
  const entry = (state: SubmissionState, method: Method, change: Change) => ({ state, destination: { method }, change });
  const approvedForm = entry('approved', 'web-form', { form } as Change);
  const draftForm = entry('draft', 'web-form', { form } as Change);
  const approvedList = entry('approved', 'github-pull-request', {} as Change);
  const answer = entry('needs_you', 'github-pull-request', {} as Change);
  expect(yourTurn([approvedForm, draftForm, approvedList, answer])).toEqual([approvedForm, answer]);
  expect(formAddressOf(approvedForm)).toBe('https://directory.example.com/submit');
  expect(formAddressOf(answer)).toBeNull();
});

test('the product site since the campaign started reads its first and its newest referring domains', () => {
  const reading = (value: number, readAt: string, runId: string) => ({ value, readAt, runId });
  const view: CampaignAuthority = {
    site: 'harbor-cafe.example.com',
    startedAt: '2026-12-01T09:00:00Z',
    points: [
      { at: '2026-12-01T09:00:00Z', referringDomains: null },
      { at: '2026-12-08T09:00:00Z', referringDomains: reading(18, '2026-12-06', 'r2') },
      { at: '2026-12-15T09:00:00Z', referringDomains: reading(30, '2026-12-14', 'r3') },
    ],
  };
  expect(authorityNotes(view)).toEqual([
    'harbor-cafe.example.com was not measured when the plan started on Dec 1, 2026.',
    'Now: 30 referring domains, read Dec 14, 2026.',
  ]);
  expect(authorityTrend(view)).toEqual({ days: ['2026-12-01', '2026-12-08', '2026-12-15'], values: [null, 18, 30] });
  const unmeasured = { ...view, points: view.points.map((point) => ({ ...point, referringDomains: null })) };
  expect(authorityNotes(unmeasured)).toEqual(['Measure harbor-cafe.example.com with a backlinks run to follow its referring domains while the plan runs.']);
});

test('a local listing says which details its page shows otherwise, and the business reads as one line', () => {
  const listing = {
    id: 'l1',
    site: 'city-guide.test',
    url: 'https://city-guide.test/places/harbor-cafe',
    checkedAt: '2026-12-18T09:00:00Z',
  };
  const differs = { ...listing, state: 'differs' as const, nameSeen: true, addressSeen: false, phoneSeen: false };
  expect(listingState(differs)).toBe('Shows another address and phone number or none. Correct it on the directory.');
  const unreadable = { ...listing, state: 'unreadable' as const, nameSeen: null, addressSeen: null, phoneSeen: null };
  expect(listingState(unreadable)).toBe('The site did not let Pinler read the page. Check it by hand.');
  const business = {
    name: 'Harbor Cafe & Bakery',
    street: '12 Quay Street',
    city: 'Example Bay',
    region: null,
    postalCode: 'EX1 2AB',
    country: 'United Kingdom',
    phone: '+44 20 7946 0123',
  };
  expect(businessLine(business)).toBe('Harbor Cafe & Bakery, 12 Quay Street, Example Bay EX1 2AB, United Kingdom. Phone +44 20 7946 0123.');
});

test('a destination shows the first letters of its first two words in its tile', () => {
  expect(monogramOf('Awesome Menus')).toBe('AM');
  expect(monogramOf('Cafe Tech Weekly')).toBe('CT');
  expect(monogramOf('local-maps.example.com')).toBe('LM');
  expect(monogramOf('élan')).toBe('É');
  expect(monogramOf('')).toBe('');
});
