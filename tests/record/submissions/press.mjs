// SPDX-License-Identifier: Apache-2.0
// Made-up press releases, entries for the results report and counts for the listing badge.

export const pressFile = 'apps/api/dist/press-releases.js';
export const reportFile = 'apps/api/dist/submission-report.js';
export const badgeFile = 'apps/api/dist/listing-badge-image.js';
export const csvFile = 'apps/web/src/lib/export.ts';
export const webPressFile = 'apps/web/src/lib/press-releases.ts';

const words = (count, word = 'word') => Array.from({ length: count }, () => word).join(' ');
const body = 'Pg Bridge 2.0 reads PostgreSQL databases for AI agents.\n\nIt adds read-only roles and query plans. ' + words(190);

const quote = (changes) => ({ text: 'We built it for our own team first.', speaker: 'Alex Example', role: 'Founder', confirmed: true, ...changes });
const release = (changes) => ({ kind: 'version', headline: 'Pg Bridge 2.0 reads PostgreSQL for AI agents', subheading: 'Read-only roles and plans',
  city: 'Lisbon', releaseDate: '2026-12-15', body, quotes: [quote({})], evidence: [], about: 'Pg Bridge is an open source server.',
  contactName: 'Sam Example', contactEmail: 'press@example.com', ...changes });

// Each release with what it tries; together they raise all twelve checks.
export const releases = [
  ['ready to approve', release({})],
  ['everything missing', release({ headline: '   ', city: ' ', releaseDate: null, body: '  \n ', quotes: [], about: ' ', contactName: '', contactEmail: null })],
  ['a headline at its limit', release({ headline: 'h'.repeat(120) })],
  ['a headline one over, counted after trimming', release({ headline: '  ' + 'h'.repeat(121) + '  ' })],
  ['a headline at its limit in letters of two bytes', release({ headline: 'é'.repeat(120) })],
  ['a headline one over in letters of two bytes', release({ headline: 'é'.repeat(121) })],
  ['a headline of 60 signs of four bytes counts 120', release({ headline: '😀'.repeat(60) })],
  ['a headline of 61 signs of four bytes counts 122', release({ headline: '😀'.repeat(61) })],
  ['words split by spaces outside ASCII', release({ body: words(100, 'a\u00a0') + '\u2003' + words(99, 'b\ufeff') + ' end' })],
  ['an accented word after a claim of the world', release({ body: body + ' The world’s élite readers.' })],
  ['no city', release({ city: '' })], ['no date', release({ releaseDate: null })],
  ['a quote left in the text', release({ body: body + ' As the founder said, "this is the fastest way" to read a database.' })],
  ['two quoted words are no quote', release({ body: '"First words" and later "second words". ' + body })],
  ['two quotes left in the text, the first is named', release({ body: 'They said "we read every database you have" and "nobody else reads them like this". ' + body })],
  ['a quote in curly marks', release({ body: body + ' The team said “we read every database you have” last week.' })],
  ['199 words', release({ body: words(199) })], ['200 words', release({ body: words(200) })], ['800 words', release({ body: words(800) })],
  ['801 words', release({ body: words(801) })], ['words split by tabs and line ends', release({ body: words(100, 'a\t') + '\n\n' + words(100, 'b\r\n') })],
  ['a quote without its speaker', release({ quotes: [quote({ speaker: ' ' })] })], ['a quote without a role', release({ quotes: [quote({ role: '' })] })],
  ['a quote not confirmed', release({ quotes: [quote({ confirmed: false })] })],
  ['three quotes, each with a problem', release({ quotes: [quote({ confirmed: false }), quote({ speaker: '', confirmed: false }), quote({ text: 'Second.', speaker: 'Kim Example', confirmed: false })] })],
  ['no about', release({ about: '  ' })], ['a contact without an e-mail', release({ contactEmail: null })], ['an e-mail without a name', release({ contactName: ' ' })],
  ['a partnership without proof', release({ kind: 'partnership' })], ['funding without proof', release({ kind: 'funding' })],
  ['funding with proof', release({ kind: 'funding', evidence: ['https://news.example.com/round'] })],
  ['a big claim in the headline', release({ headline: 'The first PostgreSQL bridge for agents' })],
  ['a big claim in the text', release({ body: body + ' It is world-class.' })], ['a claim with a curly apostrophe', release({ body: body + ' The world’s quickest reader.' })],
  ['a claim with proof', release({ body: body + ' It is industry leading.', evidence: ['https://bench.example.com'] })],
  ['words that only look like claims', release({ body: body + ' The firstborn feature is bestseller-ready.' })],
  ['blocking checks come before advice', release({ headline: '', body: words(10) + ' a revolutionary step', city: '' })],
];

const sameWords = release({ subheading: null, quotes: [quote({}), quote({ text: 'A second quote.', speaker: 'Kim Example', role: '' })],
  evidence: ['https://a.example.com', 'https://b.example.com'] });

// Texts the exports must keep as the person wrote them.
export const exports = [
  ['ready to approve', release({})],
  ['no subheading, quotes with and without a role', sameWords],
  ['signs Markdown and HTML would read', release({ headline: '# 50% <faster> & "safer" *now* [beta] `code` _x_ \\ it\'s', subheading: '   ',
    body: '- a list line\n+ another\n12. numbered\n  # heading\n\n> quoted & <b>bold</b>\nline two', about: 'About <us> & *them*.',
    quotes: [quote({ text: 'It\'s "great" <really>.' })] })],
  ['a city without a date and an empty body', release({ releaseDate: null, body: '' })],
  ['a date without a city', release({ city: '', releaseDate: '2027-02-28' })],
  ['no contact and no about', release({ about: '', contactName: '', contactEmail: null })],
  ['accents and other scripts', release({ city: 'São Paulo', headline: 'Éclair 数据桥', body: 'Ünïcödé text.\n\n\n\nSecond paragraph after blank lines.' })],
  ['a leap day and the last day of a year', release({ releaseDate: '2028-02-29' })], ['the last day of a year', release({ releaseDate: '2026-12-31' })],
];

// Quotes as the request gives them, before the release is saved.
export const quoteInputs = [
  [quote({})], [], [{ text: '  Spaces around.  ', speaker: '  Alex  ', role: '  Founder  ', confirmed: 'true' }],
  [{ text: 'No speaker yet.' }], [{ text: 'x'.repeat(600), speaker: 's'.repeat(120), role: 'r'.repeat(160), confirmed: true }],
  [{ text: 'x'.repeat(601) }], [{ text: '   ' }], [{ text: 42 }], [{ text: 'Fine.', speaker: 's'.repeat(121) }], [{ text: 'Fine.', role: 'r'.repeat(161) }],
  [{ text: 'Fine.', speaker: null, role: null }], [{ text: 'Fine.', speaker: 7 }], [quote({}), { text: '' }, { text: 'x'.repeat(601) }],
  [{ text: 'é'.repeat(600), speaker: 'é'.repeat(120), role: 'é'.repeat(160), confirmed: true }], [{ text: 'é'.repeat(601) }],
  [{ text: 'Fine.', speaker: 'é'.repeat(121) }], [{ text: 'Fine.', role: 'é'.repeat(161) }], [{ text: '😀'.repeat(300) }], [{ text: '😀'.repeat(301) }],
  [{ text: '', speaker: 's'.repeat(121) }],
];

const at = (day, hour = 9) => '2026-12-' + String(day).padStart(2, '0') + 'T' + String(hour).padStart(2, '0') + ':00:00.000Z';
const event = (kind, state, day, detail) => ({ kind, state, createdAt: at(day), ...(detail ? { detail } : {}) });
const entry = (changes) => ({ id: 'entry-1', destinationId: 'directory:glama', state: 'listed', route: 'manual',
  receipt: { kind: 'listing', url: 'https://glama.ai/mcp/servers/pg-bridge' }, createdAt: at(1), lastCheckedAt: at(14), ...changes });
const glama = { name: 'Glama', kind: 'directory', method: 'web-form' };
const followedLink = { href: 'https://github.com/example-org/pg-bridge', rel: [] };

export const reportEntries = [
  { note: 'prepared, sent, listed with a followed link', entry: entry({}), destination: glama, events: [event('prepared', 'draft', 1),
    event('approved', 'approved', 2), event('sent', 'sent', 3), event('checked', 'listed', 5, { from: 'sent', reason: 'shown', link: followedLink, indexable: true })] },
  { note: 'a link marked nofollow and ugc', entry: entry({}), destination: glama, events: [event('sent', 'sent', 3),
    event('checked', 'listed', 5, { link: { href: 'https://github.com/example-org/pg-bridge', rel: ['nofollow', 'ugc'] }, indexable: false })] },
  { note: 'a sponsored link, then a newer reading without one', entry: entry({}), destination: glama, events: [event('sent', 'sent', 3),
    event('checked', 'listed', 5, { link: { href: 'https://x.example.com', rel: ['sponsored'] }, indexable: true }), event('linked', 'listed', 9, { link: null })] },
  { note: 'a reading of the index only', entry: entry({}), destination: glama, events: [event('sent', 'sent', 3), event('checked', 'listed', 5, { indexable: false })] },
  { note: 'link facts that are not readable', entry: entry({}), destination: glama, events: [event('sent', 'sent', 3),
    event('checked', 'listed', 5, { link: { href: 5, rel: [] } }), event('linked', 'listed', 6, { link: { href: 'https://x.example.com', rel: 'nofollow' } }),
    event('linked', 'listed', 7, { link: 'https://x.example.com', indexable: 'yes' })] },
  { note: 'rel words of other kinds are dropped', entry: entry({}), destination: glama, events: [event('checked', 'listed', 5,
    { link: { href: 'https://x.example.com', rel: ['noopener', 7, 'NOFOLLOW'] } })] },
  { note: 'a reading on an event of another kind is not read', entry: entry({}), destination: glama, events: [event('sent', 'sent', 3, { link: followedLink, indexable: true }),
    event('checked', 'listed', 5, {})] },
  { note: 'sent twice, the first send counts', entry: entry({ state: 'sent' }), destination: glama, events: [event('sent', 'sent', 3),
    event('checked', 'needs_you', 4), event('sent', 'sent', 6)] },
  { note: 'removed, its last reading is not shown', entry: entry({ state: 'removed' }), destination: glama, events: [event('sent', 'sent', 3),
    event('checked', 'listed', 5, { link: followedLink, indexable: true }), event('checked', 'removed', 8, { reason: 'missing' })] },
  { note: 'the same state twice keeps the first time', entry: entry({ state: 'needs_you' }), destination: glama, events: [event('sent', 'sent', 3),
    event('checked', 'needs_you', 4), event('checked', 'needs_you', 6)] },
  { note: 'the state of the row differs from the last event', entry: entry({ state: 'accepted' }), destination: glama, events: [event('sent', 'sent', 3)] },
  { note: 'no events', entry: entry({ state: 'draft', receipt: null, route: null, lastCheckedAt: null }), destination: glama, events: [] },
  { note: 'a destination no longer shipped', entry: entry({ destinationId: 'directory:gone', state: 'declined' }), destination: null,
    events: [event('sent', 'sent', 3), event('checked', 'declined', 4)] },
];

// Cells the CSV must keep from running as formulas, quote, or carry as they are.
export const csvLines = [
  { destination: '=HYPERLINK("https://x.example.com")', destinationKind: 'directory', method: 'web-form', state: 'needs_you', route: '+agent',
    address: '-1', preparedAt: '@2026', sentAt: ' =1+1', stateSince: '\t2026', lastCheckedAt: '\r\nx', destinationId: '＝full width',
    submissionId: '﻿=after a mark', link: null, indexable: null },
  { destination: null, destinationKind: null, method: null, state: 'draft', route: null, address: null, preparedAt: '2026-12-01T09:00:00.000Z',
    sentAt: null, stateSince: null, lastCheckedAt: null, destinationId: 'directory:gone', submissionId: 'entry-2',
    link: { found: false, href: null, rel: [], followed: false }, indexable: false },
  { destination: 'Café "Directory", Ünïcödé', destinationKind: 'directory', method: 'web-form', state: 'listed', route: 'manual',
    address: 'https://x.example.com/a,b', preparedAt: '2026-12-01T09:00:00.000Z', sentAt: '2026-12-02T09:00:00.000Z',
    stateSince: '2026-12-03T09:00:00.000Z', lastCheckedAt: '2026-12-04T09:00:00.000Z', destinationId: 'directory:x', submissionId: 'entry-3',
    link: { found: true, href: 'https://x.example.com', rel: ['nofollow'], followed: false }, indexable: true },
  { destination: 'Lines\nand "quotes"', destinationKind: 'curated-list', method: 'github-pull-request', state: 'needs_you', route: 'connection',
    address: 'x', preparedAt: '2026-12-01T09:00:00.000Z', sentAt: null, stateSince: null, lastCheckedAt: null, destinationId: 'github:a/b',
    submissionId: 'entry-4', link: { found: true, href: 'https://x.example.com', rel: [], followed: true }, indexable: true },
];

export const badgeCounts = [0, 1, 2, 10, 1000, 11, 99, 100, 123456789];
