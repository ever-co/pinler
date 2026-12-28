// SPDX-License-Identifier: Apache-2.0
// The robots file tool of the old API (`apps/api/src/public-tools-robots.ts`): the report, the verdict of one crawler on
// one path, the generator and its templates, on made-up files. Crawler names are invented, apart from the tokens the old
// code names itself (its default list and the three crawlers that fall back to another group).
import { made, namedCases } from './common.mjs';

export const robotsFile = 'apps/api/src/public-tools-robots.ts';
const robotsBuilt = 'apps/api/dist/public-tools-robots.js';
const limit = 500 * 1024;

const scripts = {
  cyrillic: 'Робот для салона',
  greek: 'Ρομπότ για κομμωτήριο',
  arabic: 'روبوت للصالون',
  hebrew: 'רובוט למספרה',
  devanagari: 'सैलून के लिए रोबोट',
  han: '美容室のロボット',
  hangul: '미용실 로봇',
  thai: 'หุ่นยนต์ร้านเสริมสวย',
};

const report = (text, paths, crawlers) => {
  const input = { text };
  if (paths !== undefined) input.paths = paths;
  if (crawlers !== undefined) input.crawlers = crawlers;
  return [input];
};

const agentNames = ['Slotbot/2.1', 'Slot bot', '2bot', '_under_score', 'Slotbot (+https://example.com/bot)', 'Ślotbot', 'Slotbot*', 'Slot.bot',
  'Робот', '-dash-first'];

function reportCases() {
  const groupsOfAgents = agentNames.map((name, index) => 'User-agent: ' + name + '\nDisallow: /g' + index).join('\n');
  const delays = ['10', '2.5', '0', '1.', '.5', '-1', '1e3', '10 seconds', '', '0010', '٣', '1.25.3', ' 7 '];
  const delayGroups = delays.map((value, index) => 'User-agent: d' + 'x'.repeat(index) + '\nCrawl-delay: ' + value + '\nDisallow: /d').join('\n');
  const fields = ['Dissallow', 'useragent', 'user agent', 'sitemaps', 'site-map', 'crawldelay', 'crawl-dely', 'alow', 'disalow', 'allowed',
    'disallowed', 'request-rate', 'clean-param', 'visit-time', 'a', 'X-Robots-Tag', 'dіsallow', 'ДИСАЛЛОУ', 'dİsallow', 'allow😀', 'allow😀😀',
    'allows', 'dallow', 'user-agents', 'useragentx', 'foo'];
  const fieldLines = 'User-agent: *\n' + fields.map((field) => field + ': /x').join('\n');
  const sitemaps = ['/sitemap.xml', 'https://example.com/s.xml', 'http://example.com/s.xml', 'ftp://example.com/s.xml', 'https://',
    'example.com/s.xml', 'https://exa mple.com/s.xml', 'HTTPS://EXAMPLE.COM/S.XML', 'https://example.com/s.xml#part',
    'https://例え.テスト/サイトマップ.xml', 'mailto:a@example.com', 'https://user:pw@example.com/s.xml', 'https://[::1]/s.xml', 'HTTP://a.example'];
  const sitemapLines = sitemaps.map((url) => 'Sitemap: ' + url).join('\n') + '\nUser-agent: *\nSitemap: https://example.com/late.xml\nDisallow: /a';
  const longest = 'User-agent: *\nDisallow: /page\nAllow: /page\nDisallow: /pag*\nAllow: /p*ge\nDisallow: /a*\nDisallow: /*a\n'
    + 'Allow: /b*\nAllow: /*b\nDisallow: /%61bc\nAllow: /ab*\nDisallow: /caf%C3%A9\nAllow: /café\nDisallow: /shop\nAllow: /shop/public\n';
  const longestPaths = ['/page', '/pages', '/pageX', '/a', '/xa', '/b', '/xb', '/abc', '/abcd', '/café', '/caf%c3%a9', '/shop/public/x',
    '/shop/cart', '/p-ge'];
  const percent = 'User-agent: *\nDisallow: /%7e\nDisallow: /%2f\nDisallow: /%41\nDisallow: /%e9\nDisallow: /é\nDisallow: /a b\n'
    + 'Disallow: /"q"\nDisallow: /<x>\nDisallow: /a|b\nDisallow: /a^b\nDisallow: /a`b\nDisallow: /{c}\nDisallow: /a\\b\nDisallow: /del\u007f\n'
    + 'Disallow: /%zz\nDisallow: /100%\nDisallow: /😀\nDisallow: /%F0%9F%98%81\n';
  const percentPaths = ['/~', '/%7E', '/%2F', '/%2f', '/A', '/%41', '/a', '/%E9', '/é', '/a%20b', '/a b', '/%22q%22', '/"q"', '/%3Cx%3E', '/a%7Cb',
    '/a^b', '/a%5Eb', '/a`b', '/%7Bc%7D', '/a%5Cb', '/del%7F', '/%zz', '/100%', '/100%25', '/%F0%9F%98%80', '/😀', '/😁'];
  const stars = 'User-agent: *\nDisallow: /a$b$\nDisallow: /c*$\nDisallow: /**\nAllow: /**/ok\nDisallow: /e$*\nDisallow: /f*g*h\nAllow: /$\n';
  const starPaths = ['/', '/a$b', '/a$b$', '/c', '/cx', '/e$', '/e$x', '/f-g-h', '/f-h-g', '/ok', '/x/ok', '/fgh'];
  const onlyStar = 'User-agent: *\nDisallow: *\n';
  const anchorOnly = 'User-agent: *\nDisallow: $\nDisallow: /$\n';
  const pathForms = ['', '  ', '/', 'https://example.com', 'https://example.com/a?b#c', 'example.com', 'example.com/', 'example.com?x',
    'localhost/a', 'sub.example.co.uk:8080/a', '//example.com/a', 'HTTPS://EXAMPLE.COM/A', 'ftp://example.com/a', 'a/b', '?q', '#frag',
    'mailto:a@example.com', 'https://user:pw@example.com/a', 'éxample.com/a', 'example.c/a', 'example.123/a', '1.2.3.4/a',
    'xn--exmple-cua.com/a', 'a.b.c.example.photography/x', 'https://example.com:99999/a', 'javascript:alert(1)', '  /a  ', '/a#b?c',
    'https://example.com/a/../b', 'web+app://example.com/a', '1http://example.com/a', 'example.com:80?q', 'example.com:/a'];
  const fallback = 'User-agent: *\nDisallow: /all\nUser-agent: googlebot\nDisallow: /web\nUser-agent: Applebot\nDisallow: /apple\n';
  const fallbackCrawlers = ['Googlebot-Image', 'Googlebot-News', 'Googlebot-Video', 'Googlebot-Mobile', 'googlebot-image', 'GOOGLEBOT-NEWS',
    'Applebot-Extended', 'Applebot', 'Googlebot', 'Googlebot-Image/1.0'];
  const merged = 'User-agent: Slotbot\nDisallow: /one\nUser-agent: *\nDisallow: /all\nUser-agent: SLOTBOT\nCrawl-delay: 4\nDisallow: /two\n'
    + 'User-agent: slotbot/3\nCrawl-delay: 9\nAllow: /two/open\n';
  const scriptText = Object.entries(scripts).map(([name, words]) => '# ' + words + '\nUser-agent: *\nDisallow: /' + name + '/' + words
    + '\nSitemap: https://example.com/' + encodeURIComponent(words) + '.xml').join('\n');
  const scriptPaths = Object.entries(scripts).flatMap(([name, words]) => ['/' + name + '/' + words, '/' + name + '/' + encodeURIComponent(words)]);
  const spaces = 'User-agent: *\nDisallow: /a\u0085\n\u0085Disallow: /b\nDisallow: /c\nDisallow: /d　\nDisallow: /e x\n'
    + '﻿Disallow: /f\nDisallow:\t/g\u000b\nDisallow: /h​\n';
  const spacePaths = ['/a', '/a\u0085', '/a%C2%85', '/b', '/c', '/d', '/d%E3%80%80', '/e', '/e%E2%80%A8x', '/f', '/g', '/h', '/h%E2%80%8B'];
  return [
    ['empty text', report('')],
    ['only blanks and comments', report('\n  \n# only a comment\n\t\n')],
    ['a byte order mark before the first group', report('﻿User-agent: *\nDisallow: /a', ['/a', '/b'])],
    ['two byte order marks: only the first is removed by the reader', report('﻿﻿User-agent: *\nDisallow: /a', ['/a'])],
    ['lines that end with CR only', report('User-agent: *\rDisallow: /a\rAllow: /a/b', ['/a', '/a/b'])],
    ['mixed line ends number the lines alike', report('User-agent: *\r\nDisallow: /a\rDisallow: /b\nDisallow: /c\r\n\r\nNope', ['/a', '/b', '/c'])],
    ['field names in any case', report('uSeR-AgEnT: Slotbot\nDISALLOW: /x\nallow: /x/y\nSITEMAP: https://example.com/s.xml\ncrawl-DELAY: 3',
      ['/x', '/x/y'], ['Slotbot'])],
    ['lines without a colon', report('User-agent *\nDisallow /a\nUser-agent: *\nDisallow /b', ['/a', '/b'])],
    ['spaces around the field and the value', report('  User-agent   :   Slotbot  \n Disallow :/a\nAllow:/a/b', ['/a', '/a/b'], ['Slotbot'])],
    ['a value with a colon inside', report('User-agent: *\nDisallow: /a:b\nSitemap: https://example.com:8443/s.xml', ['/a:b', '/a'])],
    ['a comment right after the field name', report('User-agent: *\nDisallow#x: /a\nDisallow: /b#c\n# Disallow: /d', ['/a', '/b', '/b#c', '/d'])],
    ['an empty user agent', report('User-agent:\nDisallow: /a\nUser-agent:   \nAllow: /b', ['/a'])],
    ['crawler names crawlers read differently', report(groupsOfAgents, ['/g0', '/g1', '/g2', '/g3', '/g4', '/g5', '/g6', '/g7', '/g8', '/g9'],
      ['Slotbot', 'Slot', '_under_score', 'Ślotbot', 'bot', 'Робот', '-dash-first', 'Slotbot/9.9'])],
    ['rules and a crawl delay before any group', report('Allow: /a\nDisallow: /b\nCrawl-delay: 4\nUser-agent: *\nDisallow: /c', ['/a', '/b', '/c'])],
    ['an empty Disallow allows everything and ends the list of crawlers', report('User-agent: A-bot\nDisallow:\nUser-agent: B-bot\nDisallow: /b',
      ['/b'], ['A-bot', 'B-bot'])],
    ['an empty Allow ends the list of crawlers too', report('User-agent: A-bot\nAllow:\nUser-agent: B-bot\nDisallow: /', ['/x'], ['A-bot', 'B-bot'])],
    ['paths that start without a slash', report('User-agent: *\nDisallow: private\nAllow: ?q=1\nDisallow: *.pdf\nDisallow: $\nAllow: %2Fa',
      ['/private', 'private', '/?q=1', '/a.pdf', '/%2Fa'])],
    ['sitemaps of every kind', report(sitemapLines)],
    ['crawl delays of every kind', report(delayGroups, ['/d'], delays.map((_, index) => 'd' + 'x'.repeat(index)))],
    ['a crawl delay twice in one group: the last is kept', report('User-agent: *\nCrawl-delay: 1\nCrawl-delay: 2\nDisallow: /a')],
    ['fields crawlers ignore', report('User-agent: *\nHost: example.com\nHOST: www.example.com\nnoindex: /x\nNoIndex: /y\nDisallow: /a', ['/x', '/a'])],
    ['misspelt and unknown fields', report(fieldLines, ['/x'])],
    ['unknown lines between crawler lines keep one group', report('User-agent: a-bot\nFoo: bar\nUser-agent: b-bot\nDisallow: /', ['/'],
      ['a-bot', 'b-bot'])],
    ['Sitemap and Crawl-delay between rules do not end a group', report('User-agent: a-bot\nDisallow: /a\nSitemap: https://example.com/s.xml\n'
      + 'Crawl-delay: 2\nDisallow: /b\nUser-agent: b-bot\nDisallow: /c', ['/a', '/b', '/c'], ['a-bot', 'b-bot'])],
    ['the robots file itself is always allowed', report('User-agent: *\nDisallow: /', ['/robots.txt', '/robots.txt?x=1', 'https://example.com/robots.txt',
      '/robots.txt/', '/ROBOTS.TXT', '/robots.txt#top', 'robots.txt', 'example.com/robots.txt?a', '/robots.txt%3F'])],
    ['no group for the crawler and no star group', report('User-agent: Slotbot\nDisallow: /', ['/', '/a'], ['Slotbot', 'Otherbot', '*', ''])],
    ['three crawlers fall back to the Googlebot group, no other does', report(fallback, ['/web', '/all', '/apple'], fallbackCrawlers)],
    ['groups for the same crawler are merged and the first crawl delay wins', report(merged, ['/one', '/two', '/two/open', '/all'],
      ['Slotbot', 'slotbot', 'Otherbot'])],
    ['the longest rule wins and Allow wins a tie', report(longest, longestPaths, ['Slotbot'])],
    ['rules and paths in one form of percent codes', report(percent, percentPaths, ['Slotbot'])],
    ['stars and the end sign', report(stars, starPaths, ['Slotbot'])],
    ['a rule that is only a star', report(onlyStar, ['/', '/a', ''], ['Slotbot'])],
    ['a rule that is only the end sign', report(anchorOnly, ['/', '/a', ''], ['Slotbot'])],
    ['paths in every form', report('User-agent: *\nDisallow: /a\nDisallow: /example.com\nDisallow: /?\n', pathForms, ['Slotbot'])],
    ['crawlers with blanks and repeats', report('User-agent: slotbot\nDisallow: /', ['/'], ['  Slotbot  ', '', ' ', 'Slotbot', 'slotbot', 'SLOTBOT'])],
    ['only blank crawlers give the default list', report('User-agent: *\nDisallow: /a', ['/a'], [' ', ''])],
    ['only blank paths give the root', report('User-agent: *\nDisallow: /', ['', ' ', '\t'], ['Slotbot'])],
    ['no paths and no crawlers given', report('User-agent: GPTBot\nDisallow: /\nUser-agent: Slotbot\nDisallow: /x')],
    ['text in eight scripts', report(scriptText, scriptPaths, ['Slotbot'])],
    ['spaces a reader may or may not trim', report(spaces, spacePaths, ['Slotbot'])],
    ['a tab between the field and the value', report('User-agent:\tSlotbot\nDisallow:\t/a', ['/a'], ['Slotbot'])],
  ];
}

function allowedCases() {
  const text = 'User-agent: *\nDisallow: /all\nUser-agent: Slotbot\nDisallow: /slot\nAllow: /slot/open\nCrawl-delay: 3\nUser-agent: Slotbot\nDisallow: /more';
  const crawlers = ['Slotbot', ' Slotbot', 'Slotbot/2.1 (+https://example.com)', 'slotbot', '*', '', null, 'Otherbot', '2bot', 'Робот'];
  const paths = ['/slot', '/slot/open', '/more', '/all', '/', '', null, 'https://example.com/slot#x', 'example.com/all'];
  const entries = [];
  for (const crawler of crawlers) {
    for (const path of paths) entries.push([JSON.stringify(crawler) + ' asks for ' + JSON.stringify(path), [text, crawler, path]]);
  }
  entries.push(['no groups at all', ['', 'Slotbot', '/a']]);
  entries.push(['a file of comments only', ['# nothing\n', 'Slotbot', '/a']]);
  return entries;
}

const lists = { userAgents: ['*'], allow: [], disallow: [] };

function generateCases(templates) {
  const delays = [5, '5', ' 5 ', '', ' ', null, -1, '-0', 0, 0.5, '1e3', '0x10', 'abc', true, false, [], [5], {}, 1e21, 0.30000000000000004, '2.50'];
  return [
    ...Object.keys(templates).map((key) => ['the template ' + key, [templates[key]]]),
    ['an empty object', [{}]],
    ['nothing', [null]],
    ['groups that are no list', [{ groups: 'x', sitemaps: 'https://example.com/s.xml' }]],
    ['a group without crawlers is left out', [{ groups: [{ userAgents: [], disallow: ['/a'] }, { userAgents: [' ', ''] }, { disallow: ['/b'] },
      { userAgents: ['Slotbot'], disallow: ['/c'] }] }]],
    ['line breaks inside values are flattened', [{ groups: [{ userAgents: ['Slot\nbot', 'a\r\n\r\nb'], allow: ['/a\nDisallow: /'],
      disallow: ['\r/b\r'] }], sitemaps: ['https://example.com/s.xml\nUser-agent: *'] }]],
    ['values that are no text', [{ groups: [{ userAgents: [5, null, true, 'Slotbot'], allow: [0, null], disallow: [false, '/a'] }],
      sitemaps: [null, 7] }]],
    ['allow and disallow that are no list', [{ groups: [{ userAgents: ['*'], allow: '/a', disallow: { a: '/b' } }] }]],
    ['disallow lines come before allow lines', [{ groups: [{ userAgents: ['*'], allow: ['/x', '/y'], disallow: ['/z'] }] }]],
    ['blank sitemaps are dropped', [{ groups: [], sitemaps: ['', ' ', 'https://example.com/s.xml'] }]],
    ['only sitemaps', [{ sitemaps: ['https://example.com/a.xml', 'https://example.com/b.xml'] }]],
    ...delays.map((value) => ['the crawl delay ' + JSON.stringify(value), [{ groups: [{ ...lists, crawlDelay: value }] }]]),
    ['text in eight scripts', [{ groups: [{ userAgents: ['*'], disallow: Object.values(scripts).map((words) => '/' + words) }],
      sitemaps: ['https://example.com/' + scripts.han + '.xml'] }]],
  ];
}

// The line that crosses the limit is dropped, and so is every later one: lines end at, before and after the limit, in
// texts of one, two and four bytes per sign, with each kind of line end.
function largeCases() {
  const head = 'User-agent: *\nDisallow: /early\n';
  const headBytes = Buffer.byteLength(head);
  const commentUpTo = (end, sign, signBytes, lineEnd) => {
    const fill = end - headBytes - 1;
    const signs = Math.floor(fill / signBytes);
    const rest = fill - signs * signBytes;
    return [head, '#', [sign, signs], ['x', rest], lineEnd, 'Disallow: /late', lineEnd, 'Disallow: /later'];
  };
  const entries = [];
  const signs = [['x', 1], ['é', 2], ['😀', 4]];
  for (const [sign, bytes] of signs) {
    for (const end of [limit - 1, limit, limit + 1]) {
      for (const lineEnd of ['\n', '\r\n']) {
        const name = 'a comment of ' + sign + ' ends at byte ' + end + ' and lines end with ' + JSON.stringify(lineEnd);
        entries.push([name, commentUpTo(end, sign, bytes, lineEnd)]);
      }
    }
  }
  entries.push(['the file ends with a line end exactly at the limit', [head, '#', ['x', limit - headBytes - 2], '\n']]);
  entries.push(['the file ends exactly at the limit without a line end', [head, '#', ['x', limit - headBytes - 1]]]);
  entries.push(['a line end just past the limit makes the empty last line cross it', [head, '#', ['x', limit - headBytes - 1], '\n']]);
  entries.push(['a sign of four bytes crosses the limit', [head, '#', ['x', limit - headBytes - 3], '😀', '\nDisallow: /late']]);
  entries.push(['the old test: 520 comment lines of a thousand signs', ['User-agent: *\nDisallow: /early\n', ['# ' + 'x'.repeat(1000) + '\n', 520],
    'Disallow: /late\n']]);
  return entries;
}

export default async function robots(tools, answers) {
  const { robotsReport, isAllowed, parseRobots, generateRobots, robotsTemplates, defaultCrawlers } = await tools.old(robotsBuilt);
  const from = [robotsFile];
  const count = { cases: 0 };
  count.cases += await namedCases(tools, 'robots-report', from, robotsReport, reportCases(), answers);
  const verdict = (text, crawler, path) => isAllowed(parseRobots(text), crawler, path);
  count.cases += await namedCases(tools, 'robots-verdict', from, verdict, allowedCases(), answers);
  const generatedAndRead = (config) => {
    const text = generateRobots(config);
    return { text, readBack: parseRobots(text) };
  };
  count.cases += await namedCases(tools, 'robots-generate', from, generatedAndRead, generateCases(robotsTemplates), answers);
  const frozen = () => ({ defaultCrawlers, robotsTemplates, frozen: Object.isFrozen(robotsTemplates.store.groups[0].disallow) });
  count.cases += await namedCases(tools, 'robots-templates', from, frozen, [['the default crawlers and the five templates', []]], answers);
  const parsedFrom = (pieces) => parseRobots(made(pieces));
  count.cases += await namedCases(tools, 'robots-large', from, parsedFrom, largeCases().map(([name, pieces]) => [name, [pieces]]), answers);
  return count.cases;
}
