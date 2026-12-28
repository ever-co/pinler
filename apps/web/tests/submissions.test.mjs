import assert from 'node:assert/strict';
import test from 'node:test';
import {
  awaitsListingPage, canBeSent, canWriteSummary, checkableStates, citedTimes, combineEstimates, dueNote, fileLocation, goalOf,
  indexNote, isListingBadgeId, isReportShareToken, latestIndexing, latestLink, latestSearch, linkedFromLabel, linkNote,
  listedOn, listingBadgeCode, listingFacts, measuredFor, measuringProvider, ownSiteNotes, paceOf, paceSummary,
  receiptLabel, replaceableStates, reportCounts, reportShareLink, reportSiteNotes, rewriteLabels, rewritePlaceholder,
  searchNote, sentByLabel, siteFacts, targetStatus, writtenSummaryNote,
} from '../src/lib/submissions.ts';

const pullRequest = {
  method: 'github-pull-request', repository: 'example-org/awesome-example', base: { branch: 'main', sha: 'blob-1' },
  file: 'README.md', entry: '- [Pg Bridge](https://github.com/example-org/pg-bridge) - Query PostgreSQL.', line: 6,
  before: null, after: null, section: 'Databases', content: null, pullRequest: { title: 'Add Pg Bridge', body: 'Adds it.' },
  issue: null, form: null, checklist: [],
};
const server = { ...pullRequest, method: 'registry-api', repository: null, base: null, line: null, before: null, after: null,
  section: null, file: 'server.json', entry: 'Query PostgreSQL.', content: '{}', pullRequest: null,
  registry: { api: 'mcp-registry', name: 'io.github.example-org/pg-bridge' } };

test('an entry is offered for approval only when it has a way to be sent', () => {
  assert.equal(canBeSent(pullRequest), true);
  assert.equal(canBeSent({ ...pullRequest, base: null }), false);
  assert.equal(canBeSent({ ...pullRequest, method: 'registry-api', repository: null, base: null }), false);
  assert.equal(canBeSent({ ...server }), true);
  assert.equal(canBeSent({ ...pullRequest, method: 'none' }), false);
  const issue = { repository: 'example-org/servers', title: 'Add Pg Bridge', body: 'Query PostgreSQL.' };
  assert.equal(canBeSent({ ...pullRequest, method: 'github-issue', issue }), true);
  assert.equal(canBeSent({ ...pullRequest, method: 'github-issue' }), false);
  assert.equal(canBeSent({ ...pullRequest, method: 'web-form', form: { url: 'https://directory.example.com/submit' } }), true);
});

test('a list entry is rewritten as its line, a registry entry as its description, any other as its own summary', () => {
  const profileSummary = 'Query PostgreSQL from any MCP client.';
  assert.equal(rewriteLabels(pullRequest).save, 'Use this entry');
  assert.equal(rewritePlaceholder(pullRequest, profileSummary), '[Pg Bridge](https://github.com/example-org/pg-bridge) - Query PostgreSQL.');
  const entryFile = { ...pullRequest, file: 'entries/pg-bridge.json', entry: null, line: null, content: '{}' };
  assert.deepEqual(rewriteLabels(entryFile),
    { title: 'Write a summary for this destination', save: 'Use this summary', reset: 'Return to the profile summary' });
  assert.equal(rewritePlaceholder(entryFile, profileSummary), profileSummary);
  assert.deepEqual(rewriteLabels(server),
    { title: 'Rewrite the description', save: 'Use this description', reset: 'Return to the profile summary' });
  assert.equal(rewritePlaceholder(server, profileSummary), 'Query PostgreSQL.');
});

test('a connected model is offered only where the destination takes generated text', () => {
  assert.equal(canWriteSummary(null), false);
  assert.equal(canWriteSummary({ generatedText: 'allowed' }), true);
  assert.equal(canWriteSummary({ generatedText: 'disclose' }), true);
  assert.equal(canWriteSummary({ generatedText: 'forbidden' }), false);
  const suggestion = { writerId: 'claude', summary: 'Runs read-only SQL for agents.', entry: 'Runs read-only SQL for agents.',
    maxLength: 80, model: 'test-model', inputTokens: 200, outputTokens: 20 };
  assert.equal(writtenSummaryNote('Claude', suggestion),
    'Claude wrote this from your product profile, 30 of 80 characters. Read it before you use it.');
});

test('a cited site says how often answers cited it', () => {
  assert.equal(citedTimes(1), 'cited once');
  assert.equal(citedTimes(4), 'cited 4 times');
});

test('a linked list names the lists that link to it, two at most', () => {
  const source = name => ({ id: 'github:example-org/' + name, name });
  assert.equal(linkedFromLabel([source('Awesome Research')]), 'linked from Awesome Research');
  assert.equal(linkedFromLabel([source('Awesome Research'), source('Awesome Tools')]), 'linked from Awesome Research and Awesome Tools');
  assert.equal(linkedFromLabel(['Awesome Research', 'Awesome Tools', 'Awesome Data', 'Awesome Graphs'].map(source)),
    'linked from Awesome Research, Awesome Tools and 2 more');
});

test('a measured site reads its figures with the day each was read', () => {
  const reading = (value, readAt) => ({ value, readAt, runId: 'run-1' });
  const site = { site: 'tools.example.com', referringDomains: null, monthlyVisits: null };
  assert.equal(siteFacts(site), 'tools.example.com is not measured yet.');
  assert.equal(siteFacts({ ...site, referringDomains: reading(1204, '2026-12-06'), monthlyVisits: reading(3400.5, '2026-12-05') }),
    '1,204 referring domains, read 2026-12-06. About 3,401 visits a month, read 2026-12-05.');
  assert.equal(siteFacts({ ...site, monthlyVisits: reading(12, '2026-12-05') }), 'About 12 visits a month, read 2026-12-05.');
});

test('a site is measured only with a configured provider that reads both backlinks and domains', () => {
  const operation = { description: 'Read', fields: [] };
  const both = { backlinks: operation, domain: operation };
  const providers = [{ id: 'links-only', name: 'Links', capabilities: [], configured: true, operations: { backlinks: operation } },
    { id: 'unset', name: 'Unset', capabilities: [], configured: false, operations: both },
    { id: 'full', name: 'Full', capabilities: [], configured: true, operations: both }];
  assert.equal(measuringProvider(providers)?.id, 'full');
  assert.equal(measuringProvider(providers.slice(0, 2)), null);
  assert.equal(measuringProvider(undefined), null);
});

test('the two measuring runs read as one total, with a cost only when both report one in the same currency', () => {
  const cost = (minimum, maximum, samples, currency = 'USD') => ({ currency, minimum, maximum, samples });
  const run = (estimateCost, plannedCalls = null) => ({ meteredRuns: 1, plannedCalls, cost: estimateCost });
  assert.deepEqual(combineEstimates([run(cost(0.02, 0.05, 4)), run(cost(0.01, 0.03, 2))]),
    { meteredRuns: 2, plannedCalls: null, cost: { currency: 'USD', minimum: 0.03, maximum: 0.08, samples: 2 } });
  assert.equal(combineEstimates([run(cost(0.02, 0.05, 4)), run(null)]).cost, null);
  assert.equal(combineEstimates([run(cost(0.02, 0.05, 4)), run(cost(1, 2, 3, 'EUR'))]).cost, null);
  assert.equal(combineEstimates([run(null, 2), run(null, 3)]).plannedCalls, 5);
  assert.equal(combineEstimates([run(null, 2), run(null)]).plannedCalls, null);
});

test('a ranking goal falls back to fit and knows which figure it needs', () => {
  assert.equal(goalOf('reach'), 'reach');
  assert.equal(goalOf('popularity'), 'fit');
  const metrics = { site: 'tools.example.com', referringDomains: { value: 4, readAt: '2026-12-08', runId: 'run-1' }, monthlyVisits: null };
  assert.equal(measuredFor('authority', metrics), true);
  assert.equal(measuredFor('reach', metrics), false);
  assert.equal(measuredFor('reach', null), false);
  assert.equal(measuredFor('fit', null), true);
});
test('a campaign says its pace and why nothing is due', () => {
  assert.equal(paceSummary({ count: 3, per: 'day', sent: 1, remaining: 2 }), 'Up to 3 entries a day. 1 sent in the last 24 hours.');
  assert.equal(paceSummary({ count: 1, per: 'week', sent: 0, remaining: 1 }), 'Up to 1 entry a week. 0 sent in the last 7 days.');
  assert.equal(paceOf('week'), 'week');
  assert.equal(paceOf('month'), 'day');
  const destination = { id: 'directory:alpha', name: 'Alpha' };
  const target = (state, next, submission = null) => ({ destinationId: destination.id, destination, state, position: 1, decidedAt: null,
    submission, next });
  const campaign = { goal: 'fit', size: 25, paceCount: 2, pacePer: 'day', paused: false };
  const pace = { count: 2, per: 'day', sent: 2, remaining: 0 };
  const view = (targets, due, settings = campaign) => ({ campaign: settings, targets, pace, due });
  assert.equal(dueNote({ campaign: null, targets: [], pace: null, due: [] }), null);
  assert.equal(dueNote(view([target('approved', 'prepare')], [target('approved', 'prepare')])), null);
  assert.match(dueNote(view([target('approved', 'prepare')], [])), /^The pace is reached for the last 24 hours./);
  assert.match(dueNote(view([target('proposed', null)], [])), /^Nothing is due. Approve targets/);
  assert.match(dueNote(view([target('approved', 'prepare')], [], { ...campaign, paused: true })), /paused/);
  assert.equal(targetStatus(target('proposed', null)), 'Proposed');
  assert.equal(targetStatus(target('approved', 'approve', { id: 'b', state: 'needs_you' })), 'Approved, entry needs you');
  assert.equal(targetStatus({ ...target('approved', null), destination: null }), 'No longer in the catalog');
});

test('the prepared file says where it goes', () => {
  assert.equal(fileLocation(pullRequest), 'example-org/awesome-example · README.md · line 6');
  assert.equal(fileLocation({ ...pullRequest, file: 'servers/pg-bridge.json', line: null }), 'example-org/awesome-example · servers/pg-bridge.json');
  assert.equal(fileLocation(server), 'io.github.example-org/pg-bridge · server.json');
});

test('a listing is followed while it shows the product, a confirmation page never', () => {
  const listing = { kind: 'listing', url: 'https://registry.modelcontextprotocol.io/v0.1/servers/x/versions/latest' };
  assert.deepEqual(checkableStates(listing), ['sent', 'listed']);
  assert.deepEqual(checkableStates({ kind: 'pull-request', url: 'https://github.com/a/b/pull/1', number: 1 }), ['sent', 'needs_you']);
  assert.deepEqual(checkableStates({ kind: 'listing', url: 'https://directory.example.com/tools/pg-bridge' }), ['sent', 'listed']);
  assert.deepEqual(checkableStates({ kind: 'form', url: 'https://forms.example.org/thanks/pg-bridge' }), []);
});

test('other destinations are offered only once a destination removed or declined the entry', () => {
  assert.deepEqual(replaceableStates, ['declined', 'removed']);
});

test('a recorded address is named for what it is, and a confirmation leaves room for the listing page', () => {
  const form = { ...pullRequest, method: 'web-form', repository: null, base: null, form: { url: 'https://directory.example.com/submit' } };
  const page = { kind: 'listing', url: 'https://directory.example.com/tools/pg-bridge' };
  const confirmation = { kind: 'form', url: 'https://forms.example.org/thanks/pg-bridge' };
  assert.equal(receiptLabel(page, form), 'Listing page');
  assert.equal(receiptLabel(confirmation, form), 'Confirmation page');
  assert.equal(receiptLabel({ kind: 'listing', url: 'https://registry.modelcontextprotocol.io/v0.1/servers/x/versions/latest' }, server),
    'Registry listing');
  assert.equal(receiptLabel({ kind: 'pull-request', url: 'https://github.com/a/b/pull/7', number: 7 }, pullRequest), 'Pull request #7');
  assert.equal(awaitsListingPage({ state: 'sent', receipt: confirmation }), true);
  assert.equal(awaitsListingPage({ state: 'sent', receipt: page }), false);
  assert.equal(awaitsListingPage({ state: 'withdrawn', receipt: confirmation }), false);
});

test('the draft says what the destination search showed when the entry was last prepared', () => {
  const url = 'https://directory.example.com/search?q=Pg%20Bridge';
  const event = (kind, detail) => ({ id: kind, kind, state: 'draft', detail, createdAt: '2026-12-08T09:00:00Z' });
  const events = [event('approved', {}), event('refreshed', { contentHash: 'a', search: { url, state: 'unreadable' } }),
    event('prepared', { contentHash: 'a', search: { url, state: 'not-seen' } })];
  assert.deepEqual(latestSearch(events), { url, state: 'unreadable' });
  assert.equal(latestSearch([event('prepared', { contentHash: 'a' })]), null);
  assert.equal(latestSearch([event('prepared', { search: { url, state: 'found' } })]), null);
  assert.equal(searchNote('not-seen', 'Search Example'), 'Pinler searched Search Example and found no listing for this product.');
  assert.equal(searchNote('unreadable', 'Search Example'),
    'Pinler could not read the search of Search Example. Check it before you send the entry.');
  assert.equal(searchNote('seen', 'Search Example'), null, 'a match is already listed as a problem, so only its link shows');
});

test('a listing badge links its image to the page that proves the listings', () => {
  const badgeId = 'plb_' + 'b'.repeat(22);
  assert.equal(isListingBadgeId(badgeId), true);
  assert.equal(isListingBadgeId(badgeId + '/../x'), false);
  assert.equal(isListingBadgeId('pssr_' + 'b'.repeat(22)), false);
  const page = 'https://app.example.com/listed/' + badgeId;
  assert.deepEqual(listingBadgeCode('https://app.example.com', badgeId), {
    markdown: '[![Sites that list this product](' + page + '/badge.svg)](' + page + ')',
    html: '<a href="' + page + '"><img src="' + page + '/badge.svg" alt="Sites that list this product" height="20"></a>',
  });
  assert.deepEqual([0, 1, 12].map(listedOn), ['Not listed on any site yet.', 'Listed on 1 site.', 'Listed on 12 sites.']);
});

test('a report link carries its token in the fragment only', () => {
  const token = 'pssr_' + 'b'.repeat(43);
  assert.equal(isReportShareToken(token), true);
  assert.equal(isReportShareToken('pshr_' + 'b'.repeat(43)), false);
  assert.equal(isReportShareToken(token + 'c'), false);
  assert.equal(reportShareLink('https://app.example.com', 'project-1', token),
    'https://app.example.com/shared/submissions/project-1#' + token);
});

test('the product site compares its figures before the first entry went out with its newest ones', () => {
  const reading = (value, readAt, runId) => ({ value, readAt, runId });
  const site = 'pg-bridge.example.com';
  const none = { referringDomains: null, monthlyVisits: null };
  const start = { referringDomains: reading(12, '2026-11-08', 'run-1'), monthlyVisits: reading(100, '2026-11-13', 'run-2') };
  const sentAt = '2026-11-28T09:00:00.000Z';
  assert.deepEqual(ownSiteNotes({ site, firstSentAt: null, before: null, latest: none }),
    ['pg-bridge.example.com is not measured yet. Measure it before the first entry goes out to see what the listings change.']);
  assert.deepEqual(ownSiteNotes({ site, firstSentAt: null, before: null, latest: start }),
    ['pg-bridge.example.com before any entry went out: 12 referring domains, read 2026-11-08. About 100 visits a month, read 2026-11-13.']);
  assert.deepEqual(ownSiteNotes({ site, firstSentAt: sentAt, before: none, latest: none }),
    ['pg-bridge.example.com was not measured before the first entry went out on 2026-11-28. Measure it now to follow it from here.']);
  assert.deepEqual(ownSiteNotes({ site, firstSentAt: sentAt, before: start, latest: start }), [
    'pg-bridge.example.com before the first entry went out on 2026-11-28: 12 referring domains, read 2026-11-08. About 100 visits a month, read 2026-11-13.',
    'No reading since then. Measure again to compare.',
  ]);
  const grown = { ...start, referringDomains: reading(30, '2026-12-06', 'run-3') };
  assert.deepEqual(ownSiteNotes({ site, firstSentAt: sentAt, before: start, latest: grown }), [
    'pg-bridge.example.com before the first entry went out on 2026-11-28: 12 referring domains, read 2026-11-08. About 100 visits a month, read 2026-11-13.',
    'Now: 30 referring domains, read 2026-12-06. About 100 visits a month, read 2026-11-13.',
    '18 more referring domains than before.',
  ]);
  const shrunk = { ...start, referringDomains: reading(9, '2026-12-06', 'run-4') };
  assert.equal(ownSiteNotes({ site, firstSentAt: sentAt, before: start, latest: shrunk }).at(-1), '3 fewer referring domains than before.');
  const later = { referringDomains: reading(30, '2026-12-06', 'run-3'), monthlyVisits: null };
  assert.deepEqual(ownSiteNotes({ site, firstSentAt: sentAt, before: none, latest: later }), [
    'pg-bridge.example.com was not measured before the first entry went out on 2026-11-28.',
    'Now: 30 referring domains, read 2026-12-06.',
  ]);
});

test('a report states the product site figures as read, without asking its reader to measure', () => {
  const reading = (value, readAt, runId) => ({ value, readAt, runId });
  const site = 'pg-bridge.example.com';
  const none = { referringDomains: null, monthlyVisits: null };
  const start = { referringDomains: reading(12, '2026-11-08', 'run-1'), monthlyVisits: null };
  const sentAt = '2026-11-28T09:00:00.000Z';
  assert.deepEqual(reportSiteNotes({ site, firstSentAt: null, before: null, latest: none }), []);
  assert.deepEqual(reportSiteNotes({ site, firstSentAt: sentAt, before: none, latest: none }), []);
  assert.deepEqual(reportSiteNotes({ site, firstSentAt: null, before: null, latest: start }),
    ['pg-bridge.example.com before any entry went out: 12 referring domains, read 2026-11-08.']);
  assert.deepEqual(reportSiteNotes({ site, firstSentAt: sentAt, before: start, latest: start }),
    ['pg-bridge.example.com before the first entry went out on 2026-11-28: 12 referring domains, read 2026-11-08.']);
  const grown = { ...start, referringDomains: reading(30, '2026-12-06', 'run-3') };
  assert.deepEqual(reportSiteNotes({ site, firstSentAt: sentAt, before: start, latest: grown }), [
    'pg-bridge.example.com before the first entry went out on 2026-11-28: 12 referring domains, read 2026-11-08.',
    'Now: 30 referring domains, read 2026-12-06.',
    '18 more referring domains than before.',
  ]);
});

test('a listed entry says whether its listing links to the product and whether that link is followed', () => {
  const event = (kind, detail) => ({ id: kind, kind, state: 'listed', detail, createdAt: '2026-12-08T09:00:00Z' });
  const website = 'https://pg-bridge.example.com';
  const events = [event('checked', { from: 'listed', reason: 'missing', url: 'https://directory.example.com/pg-bridge' }),
    event('linked', { url: 'https://directory.example.com/pg-bridge', link: { href: website, rel: ['nofollow', 'noopener'] } }),
    event('checked', { from: 'sent', reason: 'shown', link: { href: website, rel: [] } })];
  assert.deepEqual(latestLink(events), { link: { href: website, rel: ['nofollow', 'noopener'] } });
  assert.deepEqual(latestLink([event('linked', { link: null })]), { link: null });
  assert.equal(latestLink([event('checked', { from: 'sent', reason: 'shown' })]), null, 'a check before links were read says nothing');
  assert.equal(latestLink([event('linked', { link: { href: website } })]), null);
  assert.equal(linkNote(null), 'The listing page has no link to your website or repository.');
  assert.equal(linkNote({ href: website, rel: ['noopener'] }), 'The listing links to your product, and search engines can follow that link.');
  assert.equal(linkNote({ href: website, rel: ['ugc', 'nofollow'] }),
    'The listing links to your product, marked ugc and nofollow, so search engines may not count it.');
});

test('a listed entry says when its listing page asks search engines not to index it', () => {
  const event = (kind, detail) => ({ id: kind, kind, state: 'listed', detail, createdAt: '2026-12-08T09:00:00Z' });
  const events = [event('linked', { link: null, indexable: false }), event('checked', { from: 'sent', reason: 'shown', indexable: true })];
  assert.equal(latestIndexing(events), false);
  assert.equal(latestIndexing([event('checked', { from: 'sent', reason: 'shown', link: null })]), null,
    'a check before the permission was read says nothing');
  assert.equal(indexNote(false), 'The listing page asks search engines not to index it, so search results will not show it.');
  assert.equal(indexNote(true), null);
  assert.equal(indexNote(null), null);
});

test('the printable report counts its entries by state, results first', () => {
  const lines = ['sent', 'listed', 'declined', 'listed', 'needs_you'].map(state => ({ state }));
  assert.deepEqual(reportCounts(lines), [{ state: 'listed', count: 2 }, { state: 'sent', count: 1 },
    { state: 'needs_you', count: 1 }, { state: 'declined', count: 1 }]);
  assert.deepEqual(reportCounts([]), []);
});

test('the report sums up what the last check read on a live listing', () => {
  const link = (followed, found = true) => ({ found, href: 'https://pg-bridge.example.com', rel: [], followed });
  assert.deepEqual(listingFacts({ link: null, indexable: null }), []);
  assert.deepEqual(listingFacts({ link: link(true), indexable: true }), ['Link followed']);
  assert.deepEqual(listingFacts({ link: link(false), indexable: null }), ['Link not followed']);
  assert.deepEqual(listingFacts({ link: link(false, false), indexable: false }), ['No link found', 'Page hidden from search']);
});

test('the printable report names who sent each entry', () => {
  assert.deepEqual(['agent', 'manual', 'connection', null].map(sentByLabel), ['Your agent', 'You', 'Pinler', 'Not sent']);
});
