// SPDX-License-Identifier: Apache-2.0
// Made-up questions for the rules of a pitch (`apps/api/src/pitches.ts` and the helpers of `pitches.service.ts`): the
// hash, the 14 checks with their texts, the hand-off and its `mailto:` address, the kind, the region, the recipient and
// an entry of a batch. Every answer is the old function's.
import { sourceOf } from './book.mjs';

export const pitchesFile = 'apps/api/dist/pitches.js';
const serviceFile = 'apps/api/dist/pitches.service.js';
const closingFile = 'apps/api/dist/pitch-closing.js';
const hiddenOfService = ['writingView', 'contactsView', 'senderView', 'draftOf', 'fieldsOf', 'profileText', 'kept', 'lowerOrNull',
  'mergeContacts', 'isOpen', 'closedMessage', 'writtenSubject', 'failureMessage', 'noReplyYet', 'writingMaxTokens', 'writingTimeout',
  'parallelJobs', 'interrupted', 'restarted', 'unexpected', 'stale', 'reapprove', 'shortlistFirst', 'approvedBeforeWriting'];
const serviceNames = hiddenOfService.slice(-11);

export const pageText = 'The nine best salon booking apps for 2026. We tried each app with a team of five stylists for a '
  + 'week. Booking apps cut missed visits by sending reminders. Prices start at 12 euros a month.';
const optOut = 'If you would rather not hear from me about this, reply and I will not write again.';
export const sender = { name: 'Ines Moreau', company: 'Chairbook', postalAddress: '4 Sample Lane, Exampleton',
  optOut };
const footer = 'Ines Moreau, Chairbook\n4 Sample Lane, Exampleton\n' + optOut;
const body = 'Hello Tomas,\n\nYou wrote "We tried each app with a team of five stylists" and Chairbook was built for '
  + 'that team: https://chairbook.example.com/features\n\nWould you add it to the list?';
const target = 'https://chairbook.example.com/features';

export const context = (change = {}) => ({ ownHosts: ['chairbook.example.com', 'chairbook.test'],
  prospectHost: 'www.salon-notes.example.org', pageText,
  profileText: 'Chairbook books salon visits and sends reminders. Used by 300 salons in 4 countries.', sender,
  consentRegion: null, ...change });
export const draft = (change = {}) => ({ to: 'editor@salon-notes.example.org', subject: 'One more app for your list',
  body, footer, targetUrl: target, ...change });

function hashCases() {
  const base = draft();
  return [
    ['the usual pitch', base],
    ['without a recipient', { ...base, to: null }],
    ['an empty recipient', { ...base, to: '' }],
    ['quotes and a backslash', { ...base, subject: 'The "best" list \\ 2026', body: 'He said “yes” and \'no\'.' }],
    ['line ends of three kinds', { ...base, body: 'one\ntwo\r\nthree\rfour' }],
    ['tabs and control characters', { ...base, body: 'a\tb\u0001c\u001fd\u007fe\bf\fg' }],
    ['characters outside the basic plane', { ...base, subject: 'Salons 💇‍♀️ love it 𝔸', body: 'Emoji 😀 and 𠜎 in text.' }],
    ['non-Latin text', { ...base, subject: 'Новый салон', body: '美容院の予約アプリ。مرحبا' }],
    ['a line separator and a paragraph separator', { ...base, body: 'a b c' }],
    ['a slash and an ampersand', { ...base, body: 'https://chairbook.example.com/a/b?x=1&y=2 </script>' }],
    ['every field empty', { to: null, subject: '', body: '', footer: '', targetUrl: '' }],
    ['other fields are not hashed', { ...base, kind: 'add-to-list', recipientName: 'Tomas', revision: 7 }],
    ['the footer changed', { ...base, footer: 'Ines Moreau' }],
    ['the proposed page changed', { ...base, targetUrl: 'https://chairbook.example.com/' }],
    ['a space at the end of the body', { ...base, body: body + ' ' }],
    ['a recipient in capitals', { ...base, to: 'Editor@Salon-Notes.example.org' }],
  ];
}

const offers = ['We will pay for a link.', 'I\'ll pay you for the mention.', 'We’d be happy to pay for the placement.',
  'We are willing to compensate you.', 'I am able to pay.', 'We could pay for inclusion.', 'Shall we compensate you?',
  'May I pay you to add it?', 'We pay you to list it.', 'We paid them for a backlink last year.',
  'We are paying a small sum for the guest post.', 'We offer you $150.', 'Offering 200 euros.', 'We offer 80 USD to you.',
  'We offer a fee.', 'Offering you some compensation.', 'A commission for each mention is possible.',
  'Money in exchange for a link.', 'A payment in return for your placement.', 'We like paid links.', 'Paid articles work.',
  'This is a sponsorship.', 'A sponsored newsletter slot?', 'We sponsor episodes.', 'In exchange for a fee we write.',
  'In exchange for payment.', 'We’ll be glad to pay.', 'WE WILL PAY.', 'We can compensate you for the inclusion.'];
const harmless = ['We will pay attention to your notes.', 'I would pay tribute to the editors.',
  'Clients pay a fee per booking.', 'Chairbook does not charge a fee per visit.', 'The payment page is clear.',
  'Staff compensation reports are built in.', 'Salons pay $30 a month.', 'A sponsor of the local fair.',
  'We offer a free plan.', 'It offers reminders.', 'The fee is shown before booking.', 'We paid attention.',
  'Exchange ideas for a better list.', 'Our pay day is Friday.'];

function checkCases() {
  const bare = { name: 'Ines Moreau', company: null, postalAddress: null, optOut: null };
  const long = (count) => 'word '.repeat(count).trim();
  const plus = (text) => draft({ body: body + ' ' + text });
  const cases = [
    ['the usual pitch passes', draft(), context()],
    ['an empty subject', draft({ subject: '' }), context()],
    ['a subject of spaces', draft({ subject: '   ' }), context()],
    ['an empty body', draft({ body: '' }), context()],
    ['a body of line ends', draft({ body: '\n\n' }), context()],
    ['nothing at all and no sender', draft({ subject: '', body: '', footer: '' }), context({ sender: null })],
    ['a quote of a page never read', draft(), context({ pageText: null })],
    ['no quote and a page never read', draft({ body: 'Would you add https://chairbook.example.com/ to the list?' }),
      context({ pageText: null })],
    ['a quote that is not on the page', draft({ body: body.replace('a team of five stylists', 'a chain of salons') }),
      context()],
    ['two quotes that are not on the page', draft({ body: 'You wrote "a chain of salons tried each app" and “every '
      + 'salon should switch apps now”. ' + target }), context()],
    ['a quote in other case and punctuation', draft({ body: 'You wrote "we TRIED each app, with a team of five" ' + target }),
      context()],
    ['a quote of three words', draft({ body: 'You wrote "tried each app" ' + target }), context()],
    ['a quote of seven characters', draft({ body: 'You wrote "a b c d" ' + target }), context()],
    ['a German quote', draft({ body: 'Sie schrieben „Booking apps cut missed visits“ ' + target }), context()],
    ['a German quote closed the other way', draft({ body: 'Sie schrieben „booking apps cut invented things” ' + target }),
      context()],
    ['a French quote', draft({ body: 'Vous écrivez «prices start at nine euros» ' + target }), context()],
    ['single typographic quotes with an apostrophe', draft({ body: 'You wrote ‘we’re the app every stylist picks’ ' + target }),
      context()],
    ['an inch mark', draft({ body: 'On a 27" screen the list reads well. ' + target }), context()],
    ['straight quotes inside a word', draft({ body: 'x"this is not a quote at all"y ' + target }), context()],
    ['a quote that is on the page', draft({ body: 'You wrote "booking apps cut missed visits by sending reminders" '
      + target }), context()],
    ['no link to the product', draft({ body: 'Would you add Chairbook to the list?' }), context()],
    ['a link to a subdomain of the product', draft({ body: 'See https://app.chairbook.example.com/x.' }), context()],
    ['a link to www of the product', draft({ body: 'See https://www.chairbook.test/.' }), context()],
    ['a link in capitals', draft({ body: 'See HTTPS://CHAIRBOOK.EXAMPLE.COM/FEATURES!' }), context()],
    ['a link to a third site', plus('See https://other.example.net/page and https://third.example.net/.'), context()],
    ['a link to their own site', plus('As on https://salon-notes.example.org/best.'), context()],
    ['a link to a subdomain of their site', plus('As on https://shop.salon-notes.example.org/.'), context()],
    ['a follow-up needs no own link', draft({ body: 'Did you have a chance to read it?' }), context(), { ownLink: false }],
    ['no sender saved', draft(), context({ sender: null })],
    ['a sender without a name', draft(), context({ sender: { ...sender, name: '  ' } })],
    ['a footer left empty', draft({ footer: '' }), context()],
    ['a footer of spaces', draft({ footer: '  \n ' }), context()],
    ['a sender without address and opt-out', draft(), context({ sender: bare })],
    ['a sender with spaces for address and opt-out', draft(), context({ sender: { ...sender, postalAddress: ' ', optOut: '' } })],
    ['no recipient', draft({ to: null }), context()],
    ['an empty recipient', draft({ to: '' }), context()],
    ['one person on a UK site', draft({ to: 'tomas@salon-notes.example.org' }), context({ consentRegion: 'uk' })],
    ['one person on a Canadian site', draft({ to: 'tomas@salon-notes.example.org' }), context({ consentRegion: 'ca' })],
    ['a shared mailbox on a UK site', draft({ to: 'press@salon-notes.example.org' }), context({ consentRegion: 'uk' })],
    ['a shared mailbox with a tag', draft({ to: 'Editor+tips@salon-notes.example.org' }), context({ consentRegion: 'ca' })],
    ['one person and no region', draft({ to: 'tomas@salon-notes.example.org' }), context()],
    ['an unknown share', plus('Salons save 40% of their time.'), context()],
    ['an unknown amount', plus('It costs $49.'), context()],
    ['an unknown amount in euros', plus('It costs €9,50 a month.'), context()],
    ['a known amount from the page', plus('From 12 euros, about €12.'), context()],
    ['a number inside a year', plus('Since 2040, 40% fewer gaps.'), context({ profileText: 'Ready for 2040.' })],
    ['a number with decimals', plus('A 40.5% drop.'), context({ profileText: 'A drop of 40 points.' })],
    ['a known whole number', plus('Used by 300 salons, 300 percent happier.'), context()],
    ['a million', plus('Over 3 million visits.'), context()],
    ['two unknown figures, only the first is named', plus('Save 15% and 25 percent.'), context()],
    ['180 words', draft({ body: long(176) + ' ' + target }), context()],
    ['181 words', draft({ body: long(177) + ' ' + target }), context()],
    ['words joined by punctuation', draft({ body: 'one-two,three ' + long(178) + ' ' + target }), context()],
    ['every warning at once', draft({ to: null, body: body + ' Save 40% now. See https://other.example.net/. ' + long(180) }),
      context({ sender: bare })],
    ['blocking ones come first', draft({ subject: '', to: 'tomas@salon-notes.example.org', body: 'We will pay you. '
      + '"an invented quote of many words" https://other.example.net/ 99% ' + long(185) }),
      context({ sender: { ...bare, name: 'Ines' }, consentRegion: 'uk' })],
    ['non-Latin text', draft({ subject: 'Салон', body: 'Привет! «салоны выбирают это приложение каждый день» ' + target }),
      context({ pageText: 'Салоны выбирают это приложение каждый день.' })],
  ];
  for (const sentence of offers) cases.push(['an offer of money: ' + sentence, plus(sentence), context()]);
  for (const sentence of harmless) cases.push(['no offer of money: ' + sentence, plus(sentence), context()]);
  return cases;
}

function handoffCases() {
  const cases = [
    ['the usual pitch', draft()],
    ['without a recipient', draft({ to: null })],
    ['an empty recipient', draft({ to: '' })],
    ['without a footer', draft({ footer: '' })],
    ['a body with spaces around it', draft({ body: '\n  Hello.  \n' })],
    ['an address with a hash', draft({ to: 'a#b@list.example' })],
    ['an address with a question mark and an ampersand', draft({ to: 'ed?bcc=x%40other.example&y=@list.example' })],
    ['an address with a comma', draft({ to: 'a,b@list.example' })],
    ['an address with a plus and an apostrophe', draft({ to: 'o\'neil+tips@list.example' })],
    ['an address outside ASCII', draft({ to: 'rédaction@exemple.test' })],
    ['a subject with symbols', draft({ subject: 'Ä & B = 100% "fit"?' })],
    ['characters outside the basic plane', draft({ body: 'Hi 😀 𠜎', subject: '💇' })],
  ];
  return cases;
}

// The longest body whose hand-off still fills the mail app, found by asking the old function.
function mailtoEdge(pitchHandoff) {
  const fits = (length) => pitchHandoff(draft({ body: 'x'.repeat(length) })).mailto !== null;
  let low = 0;
  let high = 2000;
  while (high - low > 1) {
    const middle = Math.floor((low + high) / 2);
    if (fits(middle)) low = middle;
    else high = middle;
  }
  return low;
}

function batchCases() {
  const id = '3f2b8c1e-7a4d-4e9b-9c1a-2b3c4d5e6f70';
  const hash = 'c'.repeat(64);
  return [{ pitchId: id, contentHash: hash }, { pitchId: id.toUpperCase(), contentHash: hash },
    { pitchId: 'not-an-id', contentHash: hash }, { pitchId: 42, contentHash: hash }, { pitchId: null, contentHash: hash },
    { contentHash: hash }, {}, { pitchId: id }, { pitchId: id, contentHash: hash.toUpperCase() },
    { pitchId: id, contentHash: 'c'.repeat(63) }, { pitchId: id, contentHash: 'c'.repeat(65) },
    { pitchId: id, contentHash: 'g'.repeat(64) }, { pitchId: id, contentHash: 64 }, { pitchId: id + ' ', contentHash: hash },
    { pitchId: '00000000-0000-0000-0000-000000000000', contentHash: hash }, { pitchId: id, contentHash: hash, extra: true }];
}

function reason(kind, detail = '') {
  return { kind, detail, runId: null, observation: null };
}

function readingOf(change = {}) {
  return { state: 'found', linksProduct: false, mentionsProduct: false, competitorsLinked: [], competitorsMentioned: [],
    language: 'en', checkedAt: '2026-06-01T10:00:00.000Z', ...change };
}

const kindCases = [
  [[reason('cited'), reason('ranking-list')], null], [[reason('ranking-list')], readingOf({ mentionsProduct: true })],
  [[reason('cited')], readingOf({ mentionsProduct: true })], [[reason('cited')], readingOf({ mentionsProduct: true, linksProduct: true })],
  [[reason('cited')], readingOf()], [[reason('cited')], null], [[reason('imported')], null], [[], null],
  [[reason('link-gap')], readingOf({ mentionsProduct: true })], [[reason('leaves-you-out'), reason('imported')], readingOf()],
];

const regionCases = [['salon-notes.example.co.uk', null], ['salon-notes.example.uk', 'fr'], ['example.ca', null],
  ['example.org', 'en-gb'], ['example.org', 'en-ca'], ['example.org', 'fr-ca'], ['example.org', 'en-us'], ['example.org', null],
  ['example.ca', 'en-gb'], ['example.UK', null], ['example.org', 'EN-GB'], ['uk.example.org', null], ['example.cat', null]];

const languageTags = ['<html lang="en-GB">', '<html lang=en_US>', '<html lang=\'fr-CA\'>', '<html lang="zh_Hant_TW">',
  '<HTML LANG="DE">', '<html class="x" lang = "pt-BR">', '<html data-lang="es">', '<html>', '<html lang="">',
  '<html lang="english">', '<html lang="e">', '<body lang="it">', '<html\nlang="nl-be">'];

function recipientCases() {
  const page = 'https://salon-notes.example.org/best';
  const point = (value, found, kind = 'email') => ({ kind, value, label: null, page: found, role: false });
  const elsewhere = 'https://salon-notes.example.org/contact';
  return [
    [[point('Tomas', page, 'author'), point('team@salon-notes.example.org', elsewhere), point('tomas@salon-notes.example.org', page)], page],
    [[point('team@salon-notes.example.org', elsewhere), point('desk@salon-notes.example.org', elsewhere)], page],
    [[point('Tomas', page, 'author')], page], [[], page],
    [[point('tomas@salon-notes.example.org', page + '/')], page],
  ];
}

const footerCases = [null, sender, { ...sender, company: null }, { ...sender, postalAddress: ' ', optOut: null },
  { name: 'Ines', company: '', postalAddress: '', optOut: '' }, { name: ' ', company: 'Chairbook', postalAddress: null, optOut: null },
  { name: 'Инес', company: '美容', postalAddress: 'Line one\nLine two', optOut: optOut }];

const refusalCases = [[{ state: 'shortlisted', host: 'salon-notes.example.org' }, []],
  [{ state: 'open', host: 'salon-notes.example.org' }, ['salon-notes.example.org']],
  [{ state: 'skipped', host: 'salon-notes.example.org' }, []],
  [{ state: 'shortlisted', host: 'shop.salon-notes.example.org' }, ['other.example', 'salon-notes.example.org']],
  [{ state: 'shortlisted', host: 'notsalon-notes.example.org' }, ['salon-notes.example.org']],
  [{ state: 'shortlisted', host: 'salon-notes.example.org' }, ['example.org']]];

const quoteCases = ['He said "yes" and “booking apps cut missed visits by sending reminders”.', '“short”', '“eight ch”',
  '„Das ist ein langes Zitat hier“ und „noch ein anderes Zitat hier”', '«les salons aiment cette application»',
  '‘it’s the app stylists keep asking for’', 'It\'s ours and we don\'t charge.', '"  spaced out quote with words  "',
  '"one"two"three four five six"', 'x"not a quote but long"y', '“unclosed quote with several words in it',
  '“💇 stylists 💇 love 💇 this 💇”', '"二つ の 言葉 です ここ"'];

const linkCases = ['See https://a.example/x.', 'Two: http://b.example/y, and https://c.example/z?q=1!', 'No link here.',
  '(https://d.example/in-brackets)', '<https://e.example/angle>', 'https://f.example/path...;:', 'HTTPS://G.EXAMPLE/UP',
  'ftp://h.example/no', 'https://i.example/é/ü', 'https://j.example/"quoted"'];

async function serviceHelpers(tools, book) {
  const service = await tools.old(serviceFile, hiddenOfService);
  const from = sourceOf(serviceFile);
  const row = { id: 'p-1', prospectId: 'q-1', kind: 'add-to-list', state: 'draft', recipient: 'Editor@Example.org',
    recipientName: 'Tomas', targetUrl: target, subject: 'One more app', body, footer, consentRegion: null, checks: [],
    contentHash: 'a'.repeat(64), approvedHash: null, approvedAt: null, revision: 3, origin: 'person', writeState: null,
    writerId: null, writeError: null, writeModel: null, writeInputTokens: null, writeOutputTokens: null, writeRequestedAt: null,
    writeStartedAt: null, writeFinishedAt: null, sentAt: null, sentVia: null, sentNote: null, skipReason: null, pageText: null,
    threadId: null, purpose: 'pitch', createdAt: '2026-06-01T10:00:00.000Z', updatedAt: '2026-06-02T10:00:00.000Z' };
  const dated = (value) => {
    const fields = ['approvedAt', 'writeRequestedAt', 'writeStartedAt', 'writeFinishedAt', 'sentAt', 'createdAt', 'updatedAt'];
    const copy = { ...value };
    for (const field of fields) if (copy[field]) copy[field] = new Date(copy[field]);
    return copy;
  };
  const label = { address: 'https://salon-notes.example.org/best', host: 'salon-notes.example.org', title: 'Best apps' };
  const rows = [['a draft', row], ['approved at its hash', { ...row, approvedHash: 'a'.repeat(64), approvedAt: '2026-06-02T09:00:00.000Z' }],
    ['approved at an older hash', { ...row, approvedHash: 'b'.repeat(64) }],
    ['a write that failed', { ...row, writeState: 'failed', writerId: 'model-one', writeError: 'Try again.', writeModel: 'small',
      writeInputTokens: 10, writeOutputTokens: 0, writeRequestedAt: '2026-06-02T09:00:00.000Z' }],
    ['a page that was read', { ...row, pageText: '' }], ['no consent region field', { ...row, consentRegion: undefined }]];
  for (const [note, value] of rows) await book.run('pitch-view', from, (item, prospect) => service.pitchView(dated(item), prospect), [value, label], { note });
  for (const [state, purpose, subject, proposed] of [['draft', 'pitch', 'Old', 'New'], ['draft', 'follow-up', 'Re: Old', 'New'],
    ['draft', 'answer', '  ', 'New'], ['draft', 'answer', 'Re: Old', '']]) {
    await book.run('written-subject', from, (current, text) => service.writtenSubject(current, text), [{ state, purpose, subject }, proposed]);
  }
  for (const state of ['sent', 'skipped', 'draft']) await book.run('closed-message', from, service.closedMessage, [{ state }]);
  const point = (kind, value) => ({ kind, value, label: null, page: 'https://salon-notes.example.org/', role: false });
  await book.run('merge-contacts', from, service.mergeContacts, [[point('email', 'a@example.org'), point('author', 'Tomas')],
    [point('email', 'A@Example.org'), point('email', 'b@example.org'), point('author-page', 'Tomas'), point('author', 'TOMAS')]]);
  await book.run('merge-contacts', from, service.mergeContacts, [[], [point('email', 'b@example.org'), point('email', 'B@example.org')]],
    { note: 'two of the added points that are the same are both kept' });
  await book.run('merge-contacts', from, service.mergeContacts, [[point('email', 'a@example.org')], []]);
  for (const profile of [null, { summary: 'Books visits.', description: '', facts: null },
    { summary: 'Books visits.', description: 'For salons.', facts: { salons: 300, countries: ['fr', 'de'] } }]) {
    await book.run('profile-text', from, service.profileText, [profile]);
  }
  await book.run('sender-view', from, service.senderView, [undefined], { note: 'no settings row' });
  await book.run('sender-view', from, service.senderView, [{ sender }]);
  await book.run('sender-view', from, service.senderView, [{ sender: null }]);
  const unreadable = (await tools.old('apps/api/dist/article-prompt.js')).UnreadableReply;
  const { HttpException, ConflictException } = tools.oldPackage('apps/api', '@nestjs/common');
  const errors = { unreadable: (message) => new unreadable(message), http: (message) => new ConflictException(message),
    plain: (message) => new Error(message), text: (message) => message };
  for (const [kind, message, stage] of [['unreadable', 'The model returned an empty pitch. Try again.', 'model'],
    ['http', 'The writer is not connected.', 'save'], ['plain', 'The model is busy. Try again in a minute.', 'model'],
    ['plain', 'Lost the connection.', 'save'], ['plain', '', 'model'], ['text', 'A string thrown', 'model']]) {
    const fail = (description, at) => service.failureMessage(errors[description.kind](description.message), at);
    await book.run('failure-message', from, fail, [{ kind, message }, stage], { note: 'the error is made from its kind' });
  }
  if (!(new HttpException('x', 409) instanceof HttpException)) throw new Error('The old error classes did not load.');
  await rowHelpers(service, from, book, row);
}

// The small helpers a pitch row goes through, and the sentences and numbers of the service.
async function rowHelpers(service, from, book, row) {
  for (const state of ['draft', 'approved', 'sent', 'skipped', 'writing', '']) {
    await book.run('is-open', from, service.isOpen, [{ ...row, state }]);
  }
  await book.run('draft-of', from, service.draftOf, [row]);
  await book.run('draft-of', from, service.draftOf, [{ ...row, recipient: null }]);
  await book.run('fields-of', from, service.fieldsOf, [row]);
  await book.run('kept', from, (current) => service.kept(undefined, current), ['kept'],
    { note: 'the value is left out: the one input is the current value' });
  for (const [value, current] of [[null, 'kept'], ['', 'kept'], ['new', 'kept'], [0, 5]]) {
    await book.run('kept', from, service.kept, [value, current]);
  }
  for (const value of [null, 'Editor@Example.ORG', '', 'ÉDITEUR@EXEMPLE.TEST']) await book.run('lower-or-null', from, service.lowerOrNull, [value]);
  const prospect = { id: 'q-1', contactsState: 'found', contactsCheckedAt: new Date('2026-06-03T00:00:00.000Z'),
    contacts: [{ kind: 'email', value: 'desk@example.org', label: null, page: 'https://example.org/', role: true }] };
  await book.run('contacts-view', from, (value) => service.contactsView({ ...value, contactsCheckedAt: value.contactsCheckedAt
    && new Date(value.contactsCheckedAt) }), [prospect]);
  await book.run('contacts-view', from, service.contactsView, [{ id: 'q-2', contactsState: null, contactsCheckedAt: null, contacts: null }]);
  await book.run('contacts-view', from, service.contactsView, [{ id: 'q-3' }], { note: 'a row without the contact fields' });
  const output = { needsYouMessage: service.needsYouMessage };
  for (const name of serviceNames) output[name] = service[name];
  book.add('pitch-service-names', from, { input: [], output, note: 'the sentences and numbers of the service' });
}

async function closing(tools, book) {
  const module = await tools.old(closingFile);
  book.add('pitch-closing', sourceOf(closingFile), { input: [], output: { skippedBeforeWriting: module.skippedBeforeWriting },
    note: 'the sentence a waiting write ends with when its prospect is skipped' });
}

export async function pitchRules(tools, book) {
  const rules = await tools.old(pitchesFile);
  const from = sourceOf(pitchesFile);
  for (const [note, value] of hashCases()) await book.run('pitch-hash', from, rules.pitchHash, [value], { note });
  for (const [note, value, given, ruleSet] of checkCases()) {
    const input = ruleSet ? [value, given, ruleSet] : [value, given];
    await book.run('pitch-checks', from, rules.pitchChecks, input, { note });
  }
  const codes = new Set(book.outputs('pitch-checks').flatMap((item) => item.output.map((check) => check.code)));
  const wanted = ['missing-subject', 'missing-body', 'payment-offer', 'page-unread', 'quote-not-on-page', 'no-own-link',
    'other-site-link', 'missing-sender', 'missing-postal-address', 'missing-opt-out', 'no-recipient', 'consent-region',
    'unsupported-figure', 'long-pitch'];
  const missing = wanted.filter((code) => !codes.has(code));
  if (missing.length) throw new Error('No case shows the check ' + missing.join(', '));
  for (const [note, value] of handoffCases()) await book.run('pitch-handoff', from, rules.pitchHandoff, [value], { note });
  const edge = mailtoEdge(rules.pitchHandoff);
  for (const length of [edge - 1, edge, edge + 1]) {
    const note = 'a body of ' + length + ' characters, at the edge of ' + rules.mailtoMaxLength;
    await book.run('pitch-handoff', from, rules.pitchHandoff, [draft({ body: 'x'.repeat(length) })], { note });
  }
  for (const value of batchCases()) await book.run('batch-approval', from, rules.batchApproval, [value]);
  for (const input of kindCases) await book.run('default-pitch-kind', from, rules.defaultPitchKind, input);
  for (const input of regionCases) await book.run('consent-region', from, rules.consentRegion, input);
  for (const html of languageTags) await book.run('page-language-tag', from, rules.pageLanguageTag, [html]);
  for (const input of recipientCases()) await book.run('default-recipient', from, rules.defaultRecipient, input);
  for (const value of footerCases) await book.run('footer-text', from, rules.footerText, [value]);
  for (const value of [draft(), draft({ footer: '' }), draft({ body: '  text  \n', footer: 'F' })]) {
    await book.run('pitch-text', from, rules.pitchText, [value]);
  }
  for (const input of refusalCases) await book.run('pitch-refusal', from, rules.pitchRefusal, input);
  for (const text of quoteCases) await book.run('quoted-passages', from, rules.quotedPassages, [text]);
  for (const text of linkCases) await book.run('links-in-text', from, rules.linksInText, [text]);
  book.add('pitch-limits', from, { input: [], output: { pitchLimits: rules.pitchLimits, mailtoMaxLength: rules.mailtoMaxLength,
    longPitchWords: rules.longPitchWords, defaultOptOut: rules.defaultOptOut, pitchKinds: rules.pitchKinds,
    pitchStates: rules.pitchStates, openPitchStates: rules.openPitchStates, pitchOrigins: rules.pitchOrigins,
    pitchSendRoutes: rules.pitchSendRoutes, pitchWriteStates: rules.pitchWriteStates }, note: 'the constants of the module' });
  await serviceHelpers(tools, book);
  await closing(tools, book);
}
