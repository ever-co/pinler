// SPDX-License-Identifier: Apache-2.0
// The structured data tool of the old API (`apps/api/src/public-tools-schema.ts`): article, FAQ and Q&A markup with
// their issues and script tag, through `structuredData(kind, fields)` as the route calls it, on made-up input.
import { namedCases } from './common.mjs';

export const schemaFile = 'apps/api/src/public-tools-schema.ts';
const schemaBuilt = 'apps/api/dist/public-tools-schema.js';

const article = {
  type: 'BlogPosting',
  headline: 'How to book a haircut online',
  description: 'Five steps to book a slot at a salon near you.',
  url: 'https://salon.example/blog/book',
  imageUrls: ['https://salon.example/images/book.png'],
  datePublished: '2026-03-14T09:30:00+01:00',
  dateModified: '2026-03-15',
  authors: [{ name: 'Inès Marchetti', url: 'https://salon.example/team/ines' }],
  publisherName: 'Salon Example',
  publisherLogoUrl: 'https://salon.example/logo.png',
};

const scripts = {
  latin: 'Réservez une coupe en ligne',
  cyrillic: 'Как записаться в салон онлайн',
  greek: 'Πώς να κλείσετε ραντεβού',
  arabic: 'كيف تحجز موعدا في الصالون',
  hebrew: 'איך לקבוע תור במספרה',
  devanagari: 'सैलून में ऑनलाइन बुकिंग कैसे करें',
  han: '美容室をオンラインで予約する方法',
  hangul: '미용실 온라인 예약 방법',
};

const withArticle = (name, changes) => [name, ['article', { ...article, ...changes }]];

function kindCases() {
  return [
    ['the kind recipe is refused', ['recipe', {}]],
    ['the kind constructor is refused', ['constructor', {}]],
    ['the kind __proto__ is refused', ['__proto__', {}]],
    ['the kind toString is refused', ['toString', {}]],
    ['the kind ARTICLE in capitals is refused', ['ARTICLE', {}]],
    ['an empty kind is refused', ['', {}]],
    ['an unknown kind and fields that are no object: the kind is named first', ['recipe', 'text']],
    ['fields that are null', ['article', null]],
    ['fields that are left out', ['faq']],
    ['fields that are text', ['qa', 'text']],
    ['fields that are a number', ['article', 42]],
    ['fields that are a list', ['article', ['article']]],
    ['fields that are true', ['faq', true]],
    ['an empty object for an article', ['article', {}]],
    ['an empty object for an FAQ', ['faq', {}]],
    ['an empty object for a Q&A', ['qa', {}]],
  ];
}

function articleCases() {
  const emoji = '😀';
  return [
    withArticle('a complete article', {}),
    withArticle('no type gives Article', { type: undefined }),
    withArticle('a blank type gives Article', { type: '  ' }),
    withArticle('the type NewsArticle', { type: 'NewsArticle' }),
    withArticle('the type Article', { type: 'Article' }),
    withArticle('an unknown type is an error and Article is written', { type: 'Recipe' }),
    withArticle('a type in small letters is an error', { type: 'blogposting' }),
    withArticle('a type with spaces around is trimmed', { type: ' NewsArticle ' }),
    withArticle('a type that is a number', { type: 5 }),
    withArticle('no headline', { headline: '' }),
    withArticle('a headline of blanks', { headline: ' \t ' }),
    withArticle('a headline of 110 signs', { headline: 'h'.repeat(110) }),
    withArticle('a headline of 111 signs', { headline: 'h'.repeat(111) }),
    withArticle('a headline of 110 emoji counts 110, not 220', { headline: emoji.repeat(110) }),
    withArticle('a headline of 111 emoji', { headline: emoji.repeat(111) }),
    withArticle('a headline of 110 accented signs made of two code points', { headline: 'é'.repeat(55) }),
    withArticle('a headline of 111 code points with a combining mark', { headline: 'é'.repeat(55) + 'e' }),
    withArticle('a headline with spaces around is trimmed before it is counted', { headline: '  ' + 'h'.repeat(110) + '  ' }),
    withArticle('a headline that is a number', { headline: 2026 }),
    withArticle('a description of blanks is left out', { description: '   ' }),
    withArticle('a description 0 stays', { description: 0 }),
    withArticle('a description false stays as text', { description: false }),
    withArticle('a description null is left out', { description: null }),
    withArticle('a relative page address', { url: '/blog/book' }),
    withArticle('an ftp page address', { url: 'ftp://salon.example/book' }),
    withArticle('a mail address as page address', { url: 'mailto:ines@salon.example' }),
    withArticle('a script address', { url: 'javascript:alert(1)' }),
    withArticle('an address with only a scheme', { url: 'https://' }),
    withArticle('an address with a space in the host', { url: 'https://sal on.example/a' }),
    withArticle('an http address', { url: 'http://salon.example/a' }),
    withArticle('an address with a name outside ASCII', { url: 'https://salón.example/réserver' }),
    withArticle('an address in capitals', { url: 'HTTPS://SALON.EXAMPLE/A' }),
    withArticle('no pictures', { imageUrls: [] }),
    withArticle('pictures that are no list', { imageUrls: 'https://salon.example/a.png' }),
    withArticle('blank pictures are skipped and keep their numbers', { imageUrls: ['', ' ', '/rel.png', null, 'https://salon.example/b.png', 'x'] }),
    withArticle('pictures that are numbers and objects', { imageUrls: [5, { url: 'https://salon.example/c.png' }, {}, false, true, 0] }),
    withArticle('pictures with spaces around are trimmed', { imageUrls: ['  https://salon.example/a.png  '] }),
    withArticle('no dates', { datePublished: '', dateModified: '' }),
    withArticle('only the modified date', { datePublished: '', dateModified: '2026-03-15' }),
    withArticle('a published date without time zone', { datePublished: '2026-03-14T09:30', dateModified: '' }),
    withArticle('dates in another form', { datePublished: '14/03/2026', dateModified: '2026-3-15' }),
    withArticle('modified the day before published, days only', { datePublished: '2026-03-14', dateModified: '2026-03-13T23:59:59Z' }),
    withArticle('modified the same day, one without time', { datePublished: '2026-03-14T23:00:00Z', dateModified: '2026-03-14' }),
    withArticle('modified before published only in UTC', { datePublished: '2026-03-14T10:00:00+01:00', dateModified: '2026-03-14T08:59:00Z' }),
    withArticle('modified after published only in UTC', { datePublished: '2026-03-14T10:00:00+01:00', dateModified: '2026-03-14T09:30:00+00:00' }),
    withArticle('modified before published in local time but after in UTC', { datePublished: '2026-03-14T10:00:00+05:00',
      dateModified: '2026-03-14T09:00:00+01:00' }),
    withArticle('the same moment', { datePublished: '2026-03-14T10:00:00+01:00', dateModified: '2026-03-14T09:00:00Z' }),
    withArticle('a wrong modified date skips the comparison', { datePublished: '2026-03-14', dateModified: '2026-02-30' }),
    withArticle('no authors', { authors: [] }),
    withArticle('authors that are no list', { authors: { name: 'Inès' } }),
    withArticle('two authors are written as a list', { authors: [{ name: 'Inès Marchetti' }, { name: 'Salon Example', type: 'Organization' }] }),
    withArticle('blank authors are skipped and keep their numbers', { authors: [{}, { name: ' ' }, { name: 'Inès', url: 'team/ines' },
      { url: 'https://salon.example/a' }] }),
    withArticle('an author that is text', { authors: ['Inès Marchetti'] }),
    withArticle('an author of an unknown type is a person', { authors: [{ name: 'Inès', type: 'Robot' }, { name: 'Org', type: 'organization' }] }),
    withArticle('an author whose only value is false is skipped', { authors: [{ name: false }, { name: true }, { name: 0 }] }),
    withArticle('a publisher name only', { publisherLogoUrl: '' }),
    withArticle('a publisher logo only', { publisherName: '' }),
    withArticle('no publisher', { publisherName: '', publisherLogoUrl: '' }),
    withArticle('a relative publisher logo', { publisherLogoUrl: 'logo.png' }),
    withArticle('every mistake at once, in the order of the issues', { type: 'Story', headline: '', url: 'x', imageUrls: ['y'],
      datePublished: '2026-13-01', dateModified: 'z', authors: [{ url: 'w' }], publisherLogoUrl: 'v' }),
    withArticle('fields the builder does not know are left out', { extra: 'x', '@context': 'https://other.example', '@type': 'Thing' }),
  ];
}

function dateCases() {
  const dates = ['2026-03-14', '2026-03-14T09:30', '2026-03-14T09:30Z', '2026-03-14T09:30:15Z', '2026-03-14T09:30:15.123Z', '2026-03-14T09:30:15.Z',
    '2026-03-14T09:30+01:00', '2026-03-14T09:30+0100', '2026-03-14T09:30+01', '2026-03-14T09:30-14:00', '2026-03-14T09:30+14:00',
    '2026-03-14T09:30+14:59', '2026-03-14T09:30+15:00', '2026-03-14T09:30+14:60', '2026-03-14T09:30+1', '2026-03-14T09:30+01:0',
    '2026-02-28', '2026-02-29', '2024-02-29', '2026-02-30', '2026-04-31', '2026-00-10', '2026-13-01', '2026-01-00', '2026-01-32',
    '2026-03-14T24:00', '2026-03-14T23:59:59', '2026-03-14T23:60', '2026-03-14T23:59:60', '2026-03-14T9:30', '2026-03-14 09:30',
    '2026-03-14t09:30', '2026-03-14T09:30z', '0000-02-29', '0004-02-29', '0096-02-29', '0099-02-29', '0100-02-29', '0400-02-29',
    '1900-02-29', '9999-12-31T23:59:59+14:00', '20260314', '2026-03', '+2026-03-14', '2026-03-14T09', ' 2026-03-14 ', '２０２６-03-14',
    '٢٠٢٦-03-14', '2026-03-14T09:30:00.123456789+05:45', '2026-03-14T09:30-00:00', '2026-03-14T09:30+00:30'];
  return dates.map((date) => ['the question date ' + JSON.stringify(date), ['qa', { question: { name: 'When?', datePublished: date },
    answers: [{ text: 'Now.', datePublished: date }] }]]);
}

function faqCases() {
  const faq = (name, items) => [name, ['faq', { items }]];
  return [
    faq('one question with its answer', [{ question: 'Can I book online?', answer: 'Yes, at any hour.' }]),
    faq('no rows', []),
    faq('rows that are no list', { question: 'a', answer: 'b' }),
    faq('only blank rows', [{}, { question: '', answer: '' }, { question: ' ', answer: '\n' }, null, '', false]),
    faq('blank rows are skipped and the numbers stay those of the caller', [{}, { question: 'Q2?', answer: 'A2.' }, { question: '', answer: '' },
      { question: 'Q4?', answer: '' }, { question: '', answer: 'A5.' }]),
    faq('a repeat found without regard to case or spaces', [{ question: 'Can I  book\tonline?', answer: 'Yes.' },
      { question: 'can i book online?', answer: 'Still yes.' }, { question: ' CAN I BOOK ONLINE? ', answer: 'Yes again.' }]),
    faq('a repeat of letters outside ASCII', [{ question: 'ÉTÉ OUVERT?', answer: 'Oui.' }, { question: 'été ouvert?', answer: 'Oui.' },
      { question: 'İSTANBUL?', answer: 'Evet.' }, { question: 'i̇stanbul?', answer: 'Evet.' }, { question: 'ΣΟΦΟΣ?', answer: 'Ναι.' },
      { question: 'σοφος?', answer: 'Ναι.' }, { question: 'σοφοσ?', answer: 'Ναι.' }]),
    faq('a repeat with other spaces', [{ question: 'a b?', answer: 'x' }, { question: 'a b?', answer: 'x' }, { question: 'a b?', answer: 'x' },
      { question: 'a\u0085b?', answer: 'x' }, { question: 'a﻿b?', answer: 'x' }]),
    faq('allowed tags pass, others are named once each in the order they come', [{ question: 'Tags?', answer:
      '<p>One <b>two</b> <span>three</span> <SPAN>four</SPAN> <img src="x"> <a href="https://salon.example">five</a> <my-tag>six</my-tag> '
      + '<H1>t</H1> <br/> <hr> <table><tr><td>x</td></tr></table> <script>x</script> <1>not a tag</1> <span unclosed</p>' }]),
    faq('a tag with attributes that hold a closing sign', [{ question: 'Q?', answer: '<span title="a>b">x</span>' }]),
    faq('tags in an answer with no tag that is not allowed', [{ question: 'Q?', answer: '<p><strong>Yes</strong>, <em>always</em>.</p><ul><li>a</li></ul>' }]),
    faq('values that are numbers', [{ question: 5, answer: 0 }, { question: 'Six?', answer: 6 }]),
    faq('a row that is text', ['Can I book online?']),
    faq('a row whose only value is true', [{ question: true }]),
    faq('answers in eight scripts', Object.entries(scripts).map(([name, words]) => ({ question: words + '?', answer: name + ': ' + words + '.' }))),
    faq('closing tags and comments in an answer cannot end the script tag', [{ question: 'Q?', answer: '</script><script>alert(1)</script><!-- x -->' },
      { question: '</SCRIPT>', answer: '<!--<!-- --> </style>' }]),
    faq('line separators in an answer', [{ question: 'Q?', answer: 'a b c' }]),
  ];
}

function qaCases() {
  const qa = (name, question, answers) => [name, ['qa', { question, answers }]];
  const counts = ['12', ' 12 ', '1e2', '0x10', '0b11', '0o7', '-1', '1.5', 'abc', '', ' ', '0', 0, 12, 1.5, '-0', '+5', '.5', '5.', '1_000', '1e21',
    1e21, true, false, null, '١٢', '１２', 'Infinity', '12px', [], [3], ' 12 ', '  12'];
  const person = { name: 'Inès' };
  return [
    qa('a question with an accepted and a suggested answer', { name: 'How do I move my booking?', text: 'I booked 9:00.', author: person,
      datePublished: '2026-03-14T09:00:00Z' }, [{ text: 'Open the mail and pick a new slot.', upvoteCount: '12', url: 'https://salon.example/q/1#a1',
      author: { name: 'Marc' }, accepted: true, datePublished: '2026-03-14T10:00:00Z' }, { text: 'Call the salon.', upvoteCount: 0, author: { name: 'Lea' } }]),
    qa('no question and no answers', undefined, undefined),
    qa('a question that is text and answers that are text', 'not an object', 'nope'),
    qa('no answers', { name: 'Q' }, []),
    qa('only blank answers', { name: 'Q' }, [{}, { text: ' ' }, null, { accepted: false }]),
    qa('accepted counts only when it is true', { name: 'Q' }, [{ text: 'a', accepted: 'true' }, { text: 'b', accepted: 1 }, { text: 'c', accepted: true }]),
    qa('one accepted answer is an object', { name: 'Q' }, [{ text: 'a', accepted: true }]),
    qa('two accepted answers are a list and a warning', { name: 'Q' }, [{ text: 'a', accepted: true }, { text: 'b', accepted: true }]),
    qa('three accepted answers', { name: 'Q' }, [{ text: 'a', accepted: true }, { text: 'b', accepted: true }, { text: 'c', accepted: true }]),
    qa('an answer marked accepted with nothing else', { name: 'Q' }, [{ accepted: true }]),
    qa('the answer count of the caller wins', { name: 'Q', answerCount: 7 }, [{ text: 'a' }]),
    ...counts.map((count) => qa('the count ' + JSON.stringify(count), { name: 'Q', answerCount: count }, [{ text: 'a', upvoteCount: count }])),
    qa('a person with an address only', { name: 'Q', author: { url: 'https://salon.example/u/1' } }, [{ text: 'a', author: { url: '/u/2' } }]),
    qa('a person that is text', { name: 'Q', author: 'Inès' }, [{ text: 'a', author: 'Marc' }]),
    qa('a person with a blank name', { name: 'Q', author: { name: '  ' } }, [{ text: 'a', author: { name: '', url: '' } }]),
    qa('answers with wrong addresses and dates', { name: 'Q', datePublished: '2026-03-14T09:00' }, [{ text: 'a', url: 'q/1', datePublished: '2026-02-30' },
      { text: 'b', url: 'https://salon.example/q/1', datePublished: '2026-03-14T09:00' }]),
    qa('blank answers are skipped and keep their numbers', { name: 'Q' }, [{}, { text: 'second', url: 'x' }, {}, { url: 'y' }]),
    qa('question text and date', { name: 'Q', text: '  The details.  ', datePublished: '2026-03-14' }, [{ text: 'a' }]),
    qa('every issue at once, in their order', { text: 't', answerCount: 'x', datePublished: 'y', author: { url: 'z' } },
      [{ url: 'u', datePublished: 'd', upvoteCount: 'v', author: { url: 'w' }, accepted: true }, { text: 'b', accepted: true }]),
    qa('a question in eight scripts', { name: scripts.han + '?', text: Object.values(scripts).join(' / '), author: { name: scripts.hangul } },
      Object.entries(scripts).map(([name, words]) => ({ text: name + ': ' + words, author: { name: words } }))),
  ];
}

export default async function schema(tools, answers) {
  const { structuredData } = await tools.old(schemaBuilt);
  const from = [schemaFile];
  let total = 0;
  total += await namedCases(tools, 'schema-kinds', from, structuredData, kindCases(), answers);
  total += await namedCases(tools, 'schema-article', from, structuredData, articleCases(), answers);
  total += await namedCases(tools, 'schema-dates', from, structuredData, dateCases(), answers);
  total += await namedCases(tools, 'schema-faq', from, structuredData, faqCases(), answers);
  total += await namedCases(tools, 'schema-qa', from, structuredData, qaCases(), answers);
  return total;
}
