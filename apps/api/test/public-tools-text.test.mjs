import test from 'node:test';
import assert from 'node:assert/strict';
import {
  crawlerMatrix,
  defaultCrawlers,
  generateRobots,
  isAllowed,
  parseRobots,
  robotsReport,
  robotsTemplates
} from '../dist/public-tools-robots.js';
import { articleSchema, faqSchema, qaSchema, scriptTag, structuredData } from '../dist/public-tools-schema.js';
import { analyzeReadability, countSyllables } from '../dist/public-tools-readability.js';

function verdict(robotsText, crawler, path) {
  return isAllowed(parseRobots(robotsText), crawler, path);
}

function fieldsOf(result) {
  return result.issues.map((issue) => `${issue.severity}:${issue.field}`);
}

function words(count, word = 'cat') {
  return Array.from({ length: count }, () => word).join(' ');
}

test('robots: parses groups across CRLF, a BOM, comments and any field case', () => {
  const text = '﻿# shop rules\r\nUSER-AGENT: Googlebot\r\n\r\n# also Bing\r\nuser-agent: Bingbot\r\nDISALLOW: /cart # no carts\r\nAllow: /cart/help\r\n';
  const parsed = parseRobots(text);
  assert.deepEqual(parsed.issues, []);
  assert.equal(parsed.groups.length, 1);
  assert.deepEqual(parsed.groups[0].userAgents, ['Googlebot', 'Bingbot']);
  assert.deepEqual(parsed.groups[0].rules, [
    { type: 'disallow', path: '/cart', line: 6 },
    { type: 'allow', path: '/cart/help', line: 7 }
  ]);
});

test('robots: reports misplaced rules, typos, bad sitemaps, bad crawl-delay and ignored fields', () => {
  const text = [
    'Disallow: /early',
    'User-agent: *',
    'Dissallow: /x',
    'Disallow: private/',
    'Crawl-delay: soon',
    'Host: example.com',
    'Sitemap: /sitemap.xml',
    'Sitemap: https://example.com/sitemap.xml',
    'Disallow:'
  ].join('\n');
  const parsed = parseRobots(text);
  assert.deepEqual(
    parsed.issues.map((issue) => [issue.line, issue.severity]),
    [
      [1, 'error'],
      [3, 'warning'],
      [4, 'warning'],
      [5, 'error'],
      [6, 'warning'],
      [7, 'error']
    ]
  );
  assert.equal(parsed.issues[1].message, 'Unknown field. Did you mean Disallow?');
  assert.deepEqual(parsed.sitemaps, [{ url: 'https://example.com/sitemap.xml', line: 8 }]);
  assert.equal(isAllowed(parsed, 'Googlebot', '/x/page').allowed, true);
});

test('robots: Sitemap and Crawl-delay lines between user-agent lines keep one group', () => {
  const parsed = parseRobots('User-agent: Bingbot\nCrawl-delay: 2.5\nSitemap: https://example.com/s.xml\nUser-agent: Slurp\nDisallow: /\n');
  assert.equal(parsed.groups.length, 1);
  assert.deepEqual(parsed.groups[0].userAgents, ['Bingbot', 'Slurp']);
  assert.equal(parsed.groups[0].crawlDelay, 2.5);
  assert.equal(isAllowed(parsed, 'Bingbot', '/page').allowed, false);
  assert.deepEqual(parsed.sitemaps, [{ url: 'https://example.com/s.xml', line: 3 }]);
});

test('robots: warns past 500 KiB and ignores the lines crawlers never read', () => {
  const filler = `# ${'x'.repeat(1000)}\n`.repeat(520);
  const parsed = parseRobots(`User-agent: *\nDisallow: /early\n${filler}Disallow: /late\n`);
  const sizeIssue = parsed.issues.find((issue) => issue.message.includes('500 KiB'));
  assert.equal(sizeIssue.severity, 'warning');
  assert.deepEqual(
    parsed.groups[0].rules.map((rule) => rule.path),
    ['/early']
  );
});

test('robots: longest match wins and Allow wins a tie', () => {
  const text = 'User-agent: *\nDisallow: /shop\nAllow: /shop/public\n';
  assert.equal(verdict(text, 'Googlebot', '/shop/public/item').allowed, true);
  assert.equal(verdict(text, 'Googlebot', '/shop/cart').allowed, false);
  assert.equal(verdict('User-agent: *\nDisallow: /page\nAllow: /page\n', 'Bingbot', '/page').allowed, true);
  assert.equal(verdict('User-agent: *\nAllow: /page\nDisallow: /page\n', 'Bingbot', '/page').allowed, true);
});

test('robots: wildcards, end anchors, percent-encoding and full URLs', () => {
  const text = 'User-agent: *\nDisallow: /*?*sort=\nDisallow: /*.pdf$\nDisallow: /caf%c3%a9\nDisallow: /foo/bar/%62%61%7A\n';
  assert.equal(verdict(text, 'Googlebot', '/list?page=2&sort=price').allowed, false);
  assert.equal(verdict(text, 'Googlebot', '/list?page=2').allowed, true);
  assert.equal(verdict(text, 'Googlebot', '/files/report.pdf').allowed, false);
  assert.equal(verdict(text, 'Googlebot', '/files/report.pdf?download=1').allowed, true);
  assert.equal(verdict(text, 'Googlebot', 'https://example.com/café/menu#top').allowed, false);
  assert.equal(verdict(text, 'Googlebot', '/foo/bar/baz').allowed, false);
});

test('robots: stars and an end anchor combine in every position', () => {
  const text = 'User-agent: *\nDisallow: /a**b*c$\nDisallow: /x*$\nDisallow: /m$n\nDisallow: /*ab*ab$\n';
  assert.equal(verdict(text, 'Googlebot', '/a-b-c').allowed, false);
  assert.equal(verdict(text, 'Googlebot', '/abcabc').allowed, false);
  assert.equal(verdict(text, 'Googlebot', '/a-b-cd').allowed, true);
  assert.equal(verdict(text, 'Googlebot', '/a-c-b').allowed, true);
  assert.equal(verdict(text, 'Googlebot', '/x').allowed, false);
  assert.equal(verdict(text, 'Googlebot', '/m$n/page').allowed, false);
  assert.equal(verdict(text, 'Googlebot', '/zab').allowed, true);
  assert.equal(verdict(text, 'Googlebot', '/zabab').allowed, false);
  assert.equal(verdict(text, 'Googlebot', '/zabXab').allowed, false);
});

test('robots: a rule full of stars against long paths takes linear time', () => {
  const text = 'User-agent: *\nDisallow: /' + '*'.repeat(16000) + 'x\nDisallow: /' + '*a'.repeat(8000) + 'x$\n';
  const parsed = parseRobots(text);
  const paths = Array.from({ length: 20 }, () => '/' + 'a'.repeat(2047));
  const crawlers = Array.from({ length: 20 }, (_, index) => 'Bot' + 'x'.repeat(index));
  const started = performance.now();
  const rows = crawlerMatrix(parsed, paths, crawlers);
  const elapsed = performance.now() - started;
  assert.equal(rows[0].results[0].allowed, true);
  assert.ok(elapsed < 1500, 'the 400 tests took ' + Math.round(elapsed) + ' ms');
});

test('robots: crawlers that obey the same group share one test per path', () => {
  const text = 'User-agent: *\n' + Array.from({ length: 33000 }, (_, index) => 'Disallow: /*q' + index).join('\n');
  const parsed = parseRobots(text);
  const paths = Array.from({ length: 20 }, (_, index) => '/' + 'a'.repeat(2040) + index);
  const started = performance.now();
  const rows = crawlerMatrix(parsed, paths, defaultCrawlers);
  const elapsed = performance.now() - started;
  assert.equal(rows.length, 20);
  assert.equal(rows[0].results.length, defaultCrawlers.length);
  assert.equal(rows[0].results[0].allowed, true);
  assert.ok(elapsed < 1500, 'the matrix took ' + Math.round(elapsed) + ' ms');
});

test('robots: reads an address without a scheme as host and path', () => {
  const text = 'User-agent: *\nDisallow: /cart\n';
  assert.equal(verdict(text, 'Googlebot', 'example.com/cart').allowed, false);
  assert.equal(verdict(text, 'Googlebot', 'www.example.co.uk:8080/cart?step=2').allowed, false);
  assert.equal(verdict(text, 'Googlebot', '//example.com/cart').allowed, false);
  assert.equal(verdict(text, 'Googlebot', 'HTTPS://example.com/cart').allowed, false);
  assert.equal(verdict(text, 'Googlebot', 'cart/item').allowed, false);
  assert.equal(verdict(text, 'Googlebot', 'example.com/shop').allowed, true);
});

test('robots: matches spaces, quotes and a bare query mark the same way in rules and paths', () => {
  const text = 'User-agent: *\nDisallow: /my page\nDisallow: /say%22hi%22\nDisallow: /*?$\n';
  assert.equal(verdict(text, 'Googlebot', '/my page/1').allowed, false);
  assert.equal(verdict(text, 'Googlebot', '/my%20page/1').allowed, false);
  assert.equal(verdict(text, 'Googlebot', '/say"hi"').allowed, false);
  assert.equal(verdict(text, 'Googlebot', '/list?').allowed, false);
  assert.equal(verdict(text, 'Googlebot', '/list').allowed, true);
});

test('robots: /robots.txt is always allowed', () => {
  const result = verdict('User-agent: *\nDisallow: /\n', 'Googlebot', 'https://example.com/robots.txt');
  assert.equal(result.allowed, true);
  assert.equal(result.rule, null);
});

test('robots: picks the most specific group, merges repeated groups and falls back to *', () => {
  const text = [
    'User-agent: *',
    'Disallow: /all',
    'User-agent: googlebot',
    'Disallow: /web',
    'User-agent: GOOGLEBOT-IMAGE',
    'Disallow: /images',
    'User-agent: Bingbot',
    'Disallow: /a',
    'User-agent: bingbot',
    'Disallow: /b'
  ].join('\n');
  const parsed = parseRobots(text);
  assert.deepEqual(isAllowed(parsed, 'Googlebot-Image', '/x').group.userAgents, ['GOOGLEBOT-IMAGE']);
  assert.deepEqual(isAllowed(parsed, 'Googlebot-News', '/x').group.userAgents, ['googlebot']);
  assert.deepEqual(isAllowed(parsed, 'Bingbot', '/b').group.userAgents, ['Bingbot', 'bingbot']);
  assert.equal(isAllowed(parsed, 'Bingbot', '/a').allowed, false);
  assert.equal(isAllowed(parsed, 'DuckDuckBot', '/all/x').allowed, false);
});

test('robots: a group for one crawler does not cover other crawlers whose name starts the same way', () => {
  const text = 'User-agent: *\nDisallow: /all\n\nUser-agent: Applebot\nDisallow: /apple\n\nUser-agent: Claude\nDisallow: /claude\n';
  const parsed = parseRobots(text);
  assert.deepEqual(isAllowed(parsed, 'Applebot-Extended', '/x').group.userAgents, ['*']);
  assert.equal(isAllowed(parsed, 'Applebot-Extended', '/apple/page').allowed, true);
  assert.deepEqual(isAllowed(parsed, 'Claude-SearchBot', '/x').group.userAgents, ['*']);
  assert.deepEqual(isAllowed(parsed, 'Googlebot-Video', '/x').group.userAgents, ['*']);
  const withGooglebot = parseRobots(text + '\nUser-agent: Googlebot\nDisallow: /web\n');
  assert.deepEqual(isAllowed(withGooglebot, 'Googlebot-Video', '/x').group.userAgents, ['Googlebot']);
});

test('robots: report defaults to the root path and the default crawlers', () => {
  const report = robotsReport({ text: 'User-agent: *\nDisallow: /private/\n\nUser-agent: GPTBot\nDisallow: /\n' });
  assert.equal(report.text, 'User-agent: *\nDisallow: /private/\n\nUser-agent: GPTBot\nDisallow: /\n');
  assert.equal(report.groups.length, 2);
  assert.deepEqual(report.sitemaps, []);
  assert.deepEqual(report.issues, []);
  assert.equal(report.matrix.length, 1);
  assert.equal(report.matrix[0].path, '/');
  assert.deepEqual(
    report.matrix[0].results.map((result) => result.crawler),
    [...defaultCrawlers]
  );
  const gptBot = report.matrix[0].results.find((result) => result.crawler === 'GPTBot');
  assert.deepEqual(gptBot, { crawler: 'GPTBot', allowed: false, ruleText: 'Disallow: /', line: 5 });
});

test('robots: report uses the given paths and crawlers', () => {
  const report = robotsReport({
    text: 'User-agent: *\nDisallow: /private/\n',
    paths: ['/private/x', ' ', '/'],
    crawlers: ['Googlebot']
  });
  assert.deepEqual(report.matrix, [
    { path: '/private/x', results: [{ crawler: 'Googlebot', allowed: false, ruleText: 'Disallow: /private/', line: 2 }] },
    { path: '/', results: [{ crawler: 'Googlebot', allowed: true, ruleText: null, line: null }] }
  ]);
  const blanks = robotsReport({ text: '', paths: [' '], crawlers: [] });
  assert.equal(blanks.matrix[0].path, '/');
  assert.equal(blanks.matrix[0].results.length, defaultCrawlers.length);
  assert.deepEqual(crawlerMatrix(parseRobots(''), ['/'], ['EverPinler'])[0].results[0].allowed, true);
});

test('robots: generates stable text and every template parses back cleanly', () => {
  const text = generateRobots({
    groups: [
      { userAgents: ['*'], allow: ['/wp-admin/admin-ajax.php'], disallow: ['/wp-admin/'], crawlDelay: 5 },
      { userAgents: ['GPTBot'], allow: [], disallow: [] }
    ],
    sitemaps: ['https://example.com/sitemap.xml']
  });
  assert.equal(
    text,
    'User-agent: *\nDisallow: /wp-admin/\nAllow: /wp-admin/admin-ajax.php\nCrawl-delay: 5\n\nUser-agent: GPTBot\nDisallow:\n\nSitemap: https://example.com/sitemap.xml\n'
  );
  for (const [key, template] of Object.entries(robotsTemplates)) {
    const parsed = parseRobots(generateRobots(template));
    assert.deepEqual(parsed.issues, [], key);
    assert.equal(parsed.groups.length, template.groups.length, key);
  }
  const aiTraining = parseRobots(generateRobots(robotsTemplates.blockAiTraining));
  assert.equal(isAllowed(aiTraining, 'GPTBot', '/blog').allowed, false);
  assert.equal(isAllowed(aiTraining, 'Googlebot', '/blog').allowed, true);
  assert.ok(Object.isFrozen(robotsTemplates.store.groups[0].disallow));
});

const validArticle = {
  type: 'BlogPosting',
  headline: 'How to write a robots.txt file',
  url: 'https://example.com/blog/robots',
  imageUrls: ['https://example.com/images/robots.png'],
  datePublished: '2026-03-14T09:30:00+01:00',
  dateModified: '2026-03-15',
  authors: [{ name: 'Alex Doe', url: 'https://example.com/team/alex' }],
  publisherName: 'Example Media',
  publisherLogoUrl: 'https://example.com/logo.png'
};

test('schema: builds article markup and omits empty fields', () => {
  const result = articleSchema({ ...validArticle, description: ' ' });
  assert.deepEqual(result.issues, []);
  assert.equal(result.json['@type'], 'BlogPosting');
  assert.equal('description' in result.json, false);
  assert.deepEqual(result.json.author, { '@type': 'Person', name: 'Alex Doe', url: 'https://example.com/team/alex' });
  assert.equal(result.text, JSON.stringify(result.json, null, 2));
});

test('schema: article errors and warnings', () => {
  const result = articleSchema({
    headline: '',
    url: '/blog',
    imageUrls: [],
    datePublished: '2026-03-14T09:30',
    dateModified: '2026-03-13',
    authors: [{ url: 'team/sam' }]
  });
  assert.deepEqual(fieldsOf(result), [
    'error:headline',
    'error:url',
    'warning:imageUrls',
    'warning:datePublished',
    'error:dateModified',
    'error:authors[0].name',
    'error:authors[0].url'
  ]);
  assert.equal(result.issues[2].message, 'Add at least one image; rich results need one.');
  const long = articleSchema({ ...validArticle, headline: 'a'.repeat(111) });
  assert.deepEqual(fieldsOf(long), ['warning:headline']);
  const broken = articleSchema({ ...validArticle, datePublished: '14/03/2026' });
  assert.deepEqual(fieldsOf(broken), ['error:datePublished']);
});

test('schema: FAQ markup, errors, duplicates and disallowed tags', () => {
  const result = faqSchema({
    items: [
      { question: 'Is it free?', answer: 'Yes, <strong>always</strong>.' },
      { question: '', answer: '' },
      { question: 'is it FREE?', answer: '<span>Still</span> yes.' },
      { question: 'Why?', answer: '' }
    ]
  });
  assert.deepEqual(fieldsOf(result), ['warning:items[2].question', 'warning:items[2].answer', 'error:items[3].answer']);
  assert.match(result.issues[1].message, /uses <span>\./);
  assert.equal(result.json.mainEntity.length, 3);
  assert.deepEqual(result.json.mainEntity[0], {
    '@type': 'Question',
    name: 'Is it free?',
    acceptedAnswer: { '@type': 'Answer', text: 'Yes, <strong>always</strong>.' }
  });
  assert.deepEqual(fieldsOf(faqSchema({ items: [] })), ['error:items']);
});

test('schema: FAQ checks a long answer of unclosed tags in linear time', () => {
  const started = performance.now();
  const result = faqSchema({ items: [{ question: 'Q?', answer: '<span>x</span> ' + '<a'.repeat(100000) }] });
  const elapsed = performance.now() - started;
  assert.match(result.issues[0].message, /uses <span>\./);
  assert.ok(elapsed < 1500, 'the check took ' + Math.round(elapsed) + ' ms');
});

test('schema: QA markup splits accepted and suggested answers', () => {
  const result = qaSchema({
    question: { name: 'How do I block one crawler?', author: { name: 'Sam' } },
    answers: [
      { text: 'Add a group for it.', upvoteCount: '12', url: 'https://example.com/q/1#a1', author: { name: 'Alex' }, accepted: true },
      { text: 'Use a meta tag.', upvoteCount: 0, author: { name: 'Kim' } }
    ]
  });
  assert.deepEqual(result.issues, []);
  const question = result.json.mainEntity;
  assert.equal(question.answerCount, 2);
  assert.equal(question.acceptedAnswer.upvoteCount, 12);
  assert.deepEqual(question.suggestedAnswer, [
    { '@type': 'Answer', text: 'Use a meta tag.', upvoteCount: 0, author: { '@type': 'Person', name: 'Kim' } }
  ]);
  const flawed = qaSchema({
    question: {},
    answers: [
      { text: 'A', accepted: true, url: '/q/1', author: { name: 'Kim' } },
      { accepted: true }
    ]
  });
  assert.deepEqual(fieldsOf(flawed), [
    'error:question.name',
    'error:answers[0].url',
    'error:answers[1].text',
    'warning:answers[1].author.name',
    'warning:answers',
    'warning:question.author.name'
  ]);
});

test('schema: structuredData dispatches and adds a safe script tag', () => {
  const result = structuredData('faq', { items: [{ question: 'Q?', answer: '</script><!-- x' }] });
  assert.deepEqual(Object.keys(result), ['json', 'text', 'script', 'issues']);
  assert.equal(result.script, scriptTag(result.text));
  const inner = result.script.slice('<script type="application/ld+json">'.length, -'</script>'.length);
  assert.equal(inner.includes('</'), false);
  assert.equal(inner.includes('<!--'), false);
  assert.deepEqual(JSON.parse(inner), result.json);
  assert.equal(structuredData('article', validArticle).json['@type'], 'BlogPosting');
  assert.equal(structuredData('qa', { question: { name: 'Q' } }).json['@type'], 'QAPage');
});

test('schema: structuredData refuses input that is not an object and unknown kinds', () => {
  for (const input of [null, undefined, 'text', 42, ['article']]) {
    assert.throws(() => structuredData('article', input), { message: 'Send the structured data fields as a JSON object.' });
  }
  assert.throws(() => structuredData('recipe', {}), { message: 'Choose a structured data kind: article, faq or qa.' });
  assert.throws(() => structuredData('constructor', {}), { message: 'Choose a structured data kind: article, faq or qa.' });
  const odd = structuredData('qa', { question: 'not an object', answers: 'nope' });
  assert.deepEqual(fieldsOf(odd), ['error:question.name', 'error:answers', 'warning:question.author.name']);
});

// Counted by hand with dictionary syllables: 47 words, 4 sentences, 68 syllables, grade 6.06, ease 72.51.
const LIBRARY_PASSAGE =
  'The library opens at nine in the morning. Visitors can borrow books, read newspapers, and use the computers for free. ' +
  "On weekends, the children's room hosts a story club that families enjoy. " +
  'Please return each book before the due date so that other readers can find it.';

test('readability: matches a hand-computed grade and reading ease', () => {
  const report = analyzeReadability(LIBRARY_PASSAGE);
  assert.equal(report.words, 47);
  assert.equal(report.sentences, 4);
  assert.equal(report.syllables, 68);
  assert.ok(Math.abs(report.fleschKincaidGrade - 6.06) <= 0.5);
  assert.ok(Math.abs(report.fleschReadingEase - 72.51) <= 0.5);
  assert.equal(report.averageSyllablesPerWord, 1.45);
  assert.equal(report.band, 'fairly easy');
  assert.deepEqual(report.tips, []);
});

test('readability: counts English syllables with the usual exceptions', () => {
  const expected = { the: 1, table: 2, settled: 2, makes: 1, places: 2, wanted: 2, jumped: 1, being: 2, radio: 3, usually: 4 };
  for (const [word, syllables] of Object.entries(expected)) {
    assert.equal(countSyllables(word), syllables, word);
  }
});

test('readability: empty or markup-only text returns zeros and no tips', () => {
  const report = analyzeReadability('  \n\n<p></p> https://example.com/page ---');
  assert.equal(report.words, 0);
  assert.equal(report.fleschKincaidGrade, 0);
  assert.equal(report.band, null);
  assert.deepEqual(report.tips, []);
});

test('readability: abbreviations, decimals and markup do not break sentence counts', () => {
  const text =
    'Dr. Smith met Mr. Jones at 5 p.m. on Main St. near the U.S. border. ' +
    'They talked, e.g. about rates of 3.5 percent, with J. K. Lee. Then they left.';
  assert.equal(analyzeReadability(text).sentences, 3);
  assert.equal(analyzeReadability('We sell apples, pears, etc. Prices vary.').sentences, 2);
  const markup = analyzeReadability('# Big heading\n\n- first item\n- second item\n\nSee [the docs](https://example.com/docs) now.\n\n<p>Last <em>one</em>.</p>');
  assert.equal(markup.paragraphs, 4);
  assert.equal(markup.sentences, 5);
});

test('readability: drops scripts, styles, comments, links with parentheses and e-mail addresses', () => {
  const text = [
    '<style>p { color: red; }</style><SCRIPT type="x">var a = "Hidden words here.";</script >Kept one.',
    '<!-- hidden note. -->Kept two.',
    'See [the Garden (2020) page](https://example.com/wiki/Garden_(2020)) today.',
    'Write to @team@example.com or sales@example.com soon.'
  ].join('\n\n');
  const report = analyzeReadability(text);
  assert.equal(report.words, 14);
  assert.equal(report.sentences, 4);
  const unclosed = analyzeReadability('<script>one two. <script>three four.');
  assert.equal(unclosed.words, 4);
});

test('readability: any text of 100,000 characters is read in linear time', () => {
  const seeds = ['[', '<a', '<!--', '<script', '<p', 'a', 'a. ', 'a.', '&a', '![](', '[a](', '\n', '| ', '---'];
  const lines = [' '.repeat(50000) + 'x', '--- ' + ' '.repeat(50000) + 'x', '\n'.repeat(50000) + '[a]: x'];
  const texts = [...seeds.map((seed) => seed.repeat(Math.ceil(100000 / seed.length)).slice(0, 100000)), ...lines];
  for (const text of texts) {
    const started = performance.now();
    analyzeReadability(text);
    const elapsed = performance.now() - started;
    assert.ok(elapsed < 1500, JSON.stringify(text.slice(0, 8)) + ' took ' + Math.round(elapsed) + ' ms');
  }
});

test('readability: tips name the numbers', () => {
  const long = analyzeReadability(Array.from({ length: 12 }, () => `${words(26)}.`).join(' '));
  assert.equal(long.longSentences.length, 10);
  assert.equal(long.longSentenceCount, 12);
  assert.ok(long.tips.includes('12 sentences have more than 25 words. Split them.'));
  const hard = analyzeReadability(
    'Comprehensive organizational transformation necessitates considerable institutional commitment.'
  );
  assert.ok(hard.tips.includes(`Grade ${hard.fleschKincaidGrade} is college level. Aim for grade 8 for a general audience.`));
  const passive = analyzeReadability('The work was finished early. The data were collected last year. The car is red. It is indeed true.');
  assert.equal(passive.passiveHints, 2);
  assert.equal(analyzeReadability(`${words(239)}.`).readingMinutes, 2);
});
