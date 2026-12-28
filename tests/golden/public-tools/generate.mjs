// SPDX-License-Identifier: Apache-2.0
// What the old public tools answer (spec 028): the robots file, structured data and readability tools on made-up input,
// the calls of their old tests, and the list of their sentences with the file that holds each one.
// The parts live in `tests/record/public-tools/`; this file puts them together and writes the README.
import { Answers, ledgerForm, matcherOf, namedCases, oldTestFile, recordOldTest, sentencesOf } from '../../record/public-tools/common.mjs';
import pageFunctions from '../../record/public-tools/page-functions.mjs';
import pages, { answerTimeoutMs, built, checksFile, chunkBytes, lookupWaitMs, nameFailures, networkFailures, readerFiles }
  from '../../record/public-tools/pages.mjs';
import readability, { readabilityFile } from '../../record/public-tools/readability.mjs';
import robots, { robotsFile } from '../../record/public-tools/robots.mjs';
import schema, { schemaFile } from '../../record/public-tools/schema.mjs';
import writing, { writingFiles } from '../../record/public-tools/writing.mjs';

const textTest = 'apps/api/test/public-tools-text.test.mjs';
const pageTest = 'packages/providers/test/public-checks.test.mjs';
// The old checkout has a parser of TypeScript that keeps line numbers; its own compiler has no such interface.
const babelParser = 'node_modules/.pnpm/@babel+parser@7.29.15/node_modules/@babel/parser';
const textFiles = [robotsFile, schemaFile, readabilityFile];

// Literals of the old files that no person reads: they never stand in an answer.
const internal = new Map([
  ['meta[name="robots" i],meta[name="googlebot" i]', 'the selector of the robots meta tags, proven by the canonical cases on directives'],
]);

async function oldTextTests(tools, answers) {
  const modules = {};
  for (const file of textFiles) modules[file.split('/').pop().replace(/\.ts$/, '.js')] = tools.oldPath(built(file));
  const tests = await recordOldTest(tools.oldPath(textTest), modules);
  return oldTestFile(tools, 'text-old-tests', [textTest, ...textFiles], tests, answers);
}

// The old page test imports the index of the providers, the crawler and the lookup gate; its own made-up web answers.
async function oldPageTests(tools, answers) {
  const modules = {
    'dist/index.js': tools.oldPath('packages/providers/dist/index.js'),
    'dist/crawler.js': tools.oldPath(built(readerFiles[0])),
    'dist/lookup-gate.js': tools.oldPath(built(readerFiles[2])),
  };
  const tests = await recordOldTest(tools.oldPath(pageTest), modules);
  return oldTestFile(tools, 'pages-old-tests', [pageTest, checksFile, readerFiles[0], readerFiles[2]], tests, answers);
}

// The checks of `golden-cases` compare members by name, so the order of members is pinned here as the JSON text.
async function memberOrder(tools) {
  const { robotsReport } = await tools.old('apps/api/dist/public-tools-robots.js');
  const { structuredData } = await tools.old('apps/api/dist/public-tools-schema.js');
  const { analyzeReadability } = await tools.old('apps/api/dist/public-tools-readability.js');
  const runs = { robotsReport, structuredData, analyzeReadability };
  const asText = async (name, ...input) => JSON.stringify(await runs[name](...input));
  const entries = [
    ['a report with a crawl delay, a sitemap and an issue', ['robotsReport', { text: 'User-agent: *\nCrawl-delay: 2\nDisallow: /a\n'
      + 'Sitemap: https://example.com/s.xml\nNoindex: /b', paths: ['/a', '/'], crawlers: ['Slotbot'] }]],
    ['a report without a crawl delay', ['robotsReport', { text: 'User-agent: Slotbot\nAllow: /\n' }]],
    ['an article with every field', ['structuredData', 'article', { type: 'NewsArticle', headline: 'Salon opens', description: 'At nine.',
      url: 'https://salon.example/news', imageUrls: ['https://salon.example/a.png', 'https://salon.example/b.png'], datePublished: '2026-03-14',
      dateModified: '2026-03-15', authors: [{ name: 'Inès', url: 'https://salon.example/ines', type: 'Person' }, { name: 'Salon', type: 'Organization' }],
      publisherName: 'Salon Example', publisherLogoUrl: 'https://salon.example/logo.png' }]],
    ['an FAQ with an issue', ['structuredData', 'faq', { items: [{ question: 'Open?', answer: '<span>Yes</span>' }, { question: 'open?', answer: 'Yes.' }] }]],
    ['a Q&A with every field', ['structuredData', 'qa', { question: { name: 'Q?', text: 'Text.', answerCount: '3', datePublished: '2026-03-14T09:00Z',
      author: { name: 'Inès', url: 'https://salon.example/ines' } }, answers: [{ text: 'A.', upvoteCount: 2, datePublished: '2026-03-14',
      url: 'https://salon.example/a', author: { name: 'Marc', url: 'https://salon.example/marc' }, accepted: true }, { text: 'B.' }] }]],
    ['a readability report with tips', ['analyzeReadability', 'Comprehensive organizational transformation necessitates considerable '
      + 'institutional commitment. It was finished.']],
    ['the readability report of an empty text', ['analyzeReadability', '']],
  ];
  return namedCases(tools, 'text-member-order', textFiles, asText, entries.map(([name, input]) => [name, input]));
}

async function sentenceList(tools, answers, name, files) {
  const parser = tools.oldPackage(babelParser, '@babel/parser');
  const lines = [];
  const unheld = [];
  for (const file of files) {
    for (const { line, parts } of await sentencesOf(parser, tools.oldPath(file))) {
      const text = ledgerForm(parts);
      const hasLetter = /\p{L}/u.test(text);
      if (!hasLetter) continue;
      const reason = internal.get(text);
      const heldBy = answers.find(matcherOf(parts));
      if (heldBy === null && reason === undefined) unheld.push(file + ':' + line + ' ' + text);
      lines.push(JSON.stringify({ file, line, text, heldBy: heldBy ?? null, internal: reason ?? null }));
    }
  }
  if (unheld.length > 0) throw new Error('No golden answer holds these sentences:\n' + unheld.join('\n'));
  tools.file(name + '.json', '{\n"from": ' + JSON.stringify(files) + ',\n"sentences": [\n' + lines.join(',\n') + '\n]\n}\n');
  return lines.length;
}

function readme(counts) {
  return `# What the old public tools answer (spec 028)

Written by \`generate.mjs\` from the old code (branch \`old\`, checkout passed via \`--old\`); never by hand.
\`node tests/golden/generate.mjs public-tools\` writes the files, \`--check\` fails when one differs.

## The text tools

| File | What it holds | Cases |
|---|---|---|
| \`text-old-tests.json\` | every call the old \`${textTest}\` made, by test name and step: the function, what it got, what it answered | ${counts.oldCalls} calls of ${counts.oldTests} tests |
| \`robots-report.json\` | \`robotsReport({ text, paths, crawlers })\`, the function behind the route | ${counts.robots} with the next four files |
| \`robots-verdict.json\` | \`isAllowed(parseRobots(text), crawler, path)\` | |
| \`robots-generate.json\` | \`generateRobots(config)\` and \`parseRobots\` of what it wrote | |
| \`robots-templates.json\` | the default crawlers, the five templates, and that the templates are frozen | |
| \`robots-large.json\` | \`parseRobots\` of texts around the limit of 500 KiB, given as pieces (below) | |
| \`schema-*.json\` | \`structuredData(kind, fields)\`, as the route calls it: kinds, article, dates, FAQ, Q&A | ${counts.schema} |
| \`readability-syllables.json\` | \`countSyllables(word)\` | ${counts.readability} with the next two files |
| \`readability-texts.json\` | \`analyzeReadability(text)\` on made-up texts | |
| \`readability-edges.json\` | texts chosen because the old figures land at the edge of a band, a tip or a rounding | |
| \`text-member-order.json\` | the JSON text of seven answers, so the order of members is pinned byte for byte | ${counts.memberOrder} |
| \`text-sentences.json\` | every literal of the three old files that holds a letter and a space, with the first case whose answer holds it | ${counts.sentences} |

Edges the search found no made text for: ${counts.missingEdges.length === 0 ? 'none' : counts.missingEdges.join('; ')}.

## The writing tools

\`writing.json\` holds ${counts.writing} cases: a tool, its input and the answer of a made-up model on this computer; then the
request the old service sent to that model and what it read in the answer. The files are ${writingFiles.map((file) => '\`' + file + '\`').join(' and ')}.

## How to read a case

- A case is \`{ name, input, output }\` or \`{ name, input, error }\`; \`input\` is the list of arguments. The checks of the crate
  \`golden-cases\` read these files: extra members such as \`name\` are ignored.
- Inputs are the values after a body was parsed: a number in a body is already a number here. The written form of
  numbers in a body is proven by the recorded answers of the routes.
- A text longer than 1,000 UTF-16 units is written as \`{ length, sha256, starts, ends }\` (the digest of its UTF-8
  bytes); a list or object whose JSON text is still longer than 20,000 is written as \`{ jsonLength, sha256 }\` of the
  old JSON text. The Rust test makes the same input and compares what it can.
- \`robots-large.json\` gives its text as pieces: a piece is a text, \`[text, times]\`, or
  \`{ "count": n, "before": text, "between": text }\`; the text is the pieces one after the other.
- The checks of \`golden-cases\` do not look at the order of members; \`text-member-order.json\` does, as JSON text.
- Crawler names are invented, except the tokens the old code names itself: its 14 default crawlers, the three that fall
  back to the \`Googlebot\` group and \`Applebot-Extended\`, and those the old tests used.
- The old code cuts texts in UTF-16 units and can leave half of an emoji at the end of a sentence. A file in UTF-8 cannot
  hold that half, so it holds the six signs of its escape: a backslash, the letter u and four hexadecimal digits from
  d800 to dfff. The Rust code that cuts the same text writes these six signs where it would leave half a character.

${pagesPart(counts)}`;
}

function pagesPart(counts) {
  const { counts: pageCounts, codes, outcomes, routes } = counts.pages;
  const functions = counts.pageFunctions;
  const failureKinds = Object.entries(networkFailures).map(([kind, code]) => '`' + kind + '` (' + code + ')').join(', ');
  const nameKinds = Object.entries(nameFailures).map(([kind, code]) => '`' + kind + '` (' + code + ')').join(', ');
  return `## The page checks

| File | What it holds | Cases |
|---|---|---|
| \`pages-old-tests.json\` | every call the old \`${pageTest}\` made, by test name and step; \`web\` lists what the test's own made-up web was asked and answered, sorted | ${counts.oldPageCalls} calls of ${counts.oldPageTests} tests |
| \`page-web.json\` | the made-up web: ${routes} addresses with their answers, and the names that fail or have other addresses | |
| \`pages-outline.json\` | \`pageOutline(publicTarget(typed), web)\`, with the robots rules of the crawler, redirects, sizes and failures | ${pageCounts['pages-outline']} |
| \`pages-sitemaps.json\` | \`sitemapUrls(publicTarget(typed), web)\` | ${pageCounts['pages-sitemaps']} |
| \`pages-canonical.json\` | \`canonicalCheck(publicTarget(typed), web)\` | ${pageCounts['pages-canonical']} |
| \`pages-robots-file.json\` | \`readRobotsTxt(publicTarget(typed), web)\` | ${pageCounts['pages-robots-file']} |
| \`pages-robots-site.json\` | what the robots tool answers for a site: \`{ source, ...robotsReport({ text, paths, crawlers }) }\` | ${pageCounts['pages-robots-site']} |
| \`pages-broken-links.json\` | \`brokenLinks(publicTarget(typed), { scope, maxPages }, web)\` | ${pageCounts['pages-broken-links']} |
| \`pages-targets.json\` | \`publicTarget(typed).href\`: what a person types becomes an address | ${functions.targets} |
| \`pages-failures.json\` | \`describeFailure(error)\`: the sentence a person reads for each kind of failure | ${functions.failures} |
| \`pages-addresses.json\` | the addresses the old reader refuses (\`pinnedAgent\`), typed or given by a name | ${functions.addresses} |
| \`pages-scope.json\` | \`checkScope(address, domain)\`: what a crawl of one site may read | ${functions.scope} |
| \`pages-sentences.json\` | every literal of \`${checksFile}\` with a letter and a space, with the first case that holds it | ${counts.pageSentences} |

Every finding code of the old file (${codes.join(', ')}) and every outcome of a link (${outcomes.join(', ')}) is
reached; the generator stops when one is not.

### The made-up web

- \`routes\` maps a full address to \`{ status, headers, body }\` or to \`{ failure }\`; any other address answers
  \`otherwise\` (404). \`headers\` is an object, or a list of pairs when a name comes twice. \`body\` is a text, pieces as in
  \`robots-large.json\` (\`{ "pieces": [...] }\`), or bytes (\`{ "base64": ... }\`).
- A request goes the way of the old reader: the address must be in the scope of the site the check reads
  (\`checkScope\`), then its name is looked up, then the address answers. \`names\` gives a name its addresses (a private
  one is refused) or a failure: ${nameKinds}, or \`no answer\`, which ends after ${lookupWaitMs / 1000} seconds with the
  EAI_AGAIN of the old lookup gate. Every other name has one public address.
- \`failure\` is a connection that fails after the name was found: ${failureKinds}. The old reader gets these as a
  \`TypeError\` whose cause carries the code.
- \`delayMs\` is how long the answer takes. The clock of a check stands still between requests and moves only by these
  delays and by a name server that does not answer. An answer that takes ${answerTimeoutMs / 1000} seconds or more fails
  as a timeout after ${answerTimeoutMs / 1000} seconds. A check ends after 40 seconds (page and sitemap) or 75 seconds
  (site) of that clock.
- A body is read in pieces of ${chunkBytes} bytes, and the transfer limit of a check counts them. A page or robots file
  over 2,000,000 bytes fails, a sitemap over 10,000,000 bytes fails; both count bytes, not signs. A request for the
  status only gets no body.
- Each case has \`asked\`: the requests the check sent, sorted, as \`GET <address> | accept: <header>\`, with
  \`| status only\` and \`| at most <n> bytes\` when the check asked so. The order of requests that run at once is not
  part of the answer.
- Links are checked eight at a time. Which links go unchecked when the 50 requests to one other site or the requests of
  the check run out depends on that order. In the old order each of the eight takes the next link of the page and the
  answers come back in the order they were asked. A Rust test that runs them in another order compares the counts, the
  notes and the reasons.
- The old test of the lookup gate and two old cases about private addresses use the real reader of the old code. None
  of them sends anything: the addresses are refused before a connection, and the name server of the gate is a function
  of the test.
`;
}

export default async function generate(tools) {
  const answers = new Answers();
  const counts = {};
  const old = await oldTextTests(tools, answers);
  counts.oldTests = old.tests;
  counts.oldCalls = old.calls;
  counts.robots = await robots(tools, answers);
  counts.schema = await schema(tools, answers);
  const read = await readability(tools, answers);
  counts.readability = read.total;
  counts.missingEdges = read.missing;
  counts.memberOrder = await memberOrder(tools);
  counts.sentences = await sentenceList(tools, answers, 'text-sentences', textFiles);
  const oldPages = await oldPageTests(tools, answers);
  counts.oldPageTests = oldPages.tests;
  counts.oldPageCalls = oldPages.calls;
  counts.pages = await pages(tools, answers);
  counts.pageFunctions = await pageFunctions(tools, answers);
  counts.pageSentences = await sentenceList(tools, answers, 'pages-sentences', [checksFile]);
  counts.writing = await writing(tools);
  tools.file('README.md', readme(counts));
}
