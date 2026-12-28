// SPDX-License-Identifier: Apache-2.0
// Made-up questions for the rules of buyer questions (`apps/api/src/buyer-questions.ts` and the helpers of
// `buyer-questions.service.ts`): one wording per question, competitors as sites, suggestions from each source, what a
// page says about the product, the filters of the cited pages, and the id of a cited page. Every answer is the old code's.
import { sourceOf } from './book.mjs';

const questionsFile = 'apps/api/dist/buyer-questions.js';
const serviceFile = 'apps/api/dist/buyer-questions.service.js';
const hiddenOfService = ['hostOf', 'bareHost', 'siteHostOf', 'present', 'brandTerms', 'checkView', 'competitorOf', 'pageView',
  'questionInput', 'routeKey'];

const questionLists = [
  ['  Which salon  booking app is best? ', 'which salon booking app is best', 'Best in 2026?', 'Best in 2027?', '???'],
  ['What is the best app?', 'WHAT IS THE BEST APP!!!', 'what is the best app (2025)', 'What is the best app 1999?'],
  ['Quelle application de réservation ?', 'quelle application de reservation', 'Welche App ist die beste?'],
  ['美容院の予約アプリはどれ？', '美容院の予約アプリはどれ', '😀', '💇 salon app?', 'salon app'],
  ['', '   ', 'a', 'A.'], ['Line\nbreak\tand  spaces', 'line break and spaces'], ['Best in 20260?', 'Best in 2026?'],
];

const competitorValues = ['https://www.Rival.example/pricing', 'rival.example', 'book.example.co.uk', 'not a site', 'localhost',
  'ftp://rival.example/x', 'mailto:sales@rival.example', 'http://user:pw@rival.example:8080/x', 'RIVAL.EXAMPLE.', 'www.rival.example',
  '  rival.example  ', '', '192.0.2.4', 'bücher.example', 'rival.example/path?x#y', 'https://', 'rival_example.com', '-rival.example',
  'a'.repeat(64) + '.example'];

function idea(keyword, score, volume = null, runId = 'run-1') {
  return { keyword, score, volume, runId };
}

const base = { keywords: [], categories: [], kind: null, competitors: [], brandTerms: [], saved: [], language: 'en', limit: 15 };

function suggestionCases() {
  const keywords = [idea('salon booking software', 9, 1300), idea('how to reduce salon no-shows', 2, 480, 'run-2'),
    idea('chairbook pricing', 20, 90), idea('best barber POS', 4), idea('top 10 nail apps', 3), idea('Is a booking app worth it', 5),
    idea('what   salon app?', 1)];
  return [
    ['every source in English', { ...base, keywords, categories: ['Salon booking', 'SMS reminders'], kind: 'saas',
      competitors: ['rival.example'], brandTerms: ['Chairbook'] }],
    ['English of Britain', { ...base, language: 'en-GB', keywords: keywords.slice(0, 3), categories: ['Salon CRM'], kind: 'web-app' }],
    ['English in capitals', { ...base, language: 'EN', keywords: keywords.slice(3), categories: ['booking'] }],
    ['French keeps the keyword', { ...base, language: 'fr', keywords: [idea('logiciel de réservation salon', 3),
      idea('comment réduire les absences', 2)], categories: ['Réservation'], competitors: ['rival.example'] }],
    ['German with a question word', { ...base, language: 'de', keywords: [idea('what salon app', 3), idea('beste salon app', 2)] }],
    ['a kind whose noun is already there', { ...base, categories: ['Booking API', 'Salon app'], kind: 'api' }],
    ['every kind of product', { ...base, categories: ['Salon'], kind: 'mcp-server', limit: 50 }],
    ['an unknown kind', { ...base, categories: ['Salon'], kind: 'robot' }],
    ['acronyms stay in capitals', { ...base, categories: ['CRM and POS for SALONS', 'A b'], kind: 'cli' }],
    ['the limit', { ...base, limit: 1, saved: ['What is the best CRM for salons?'], keywords: [idea('best CRM for salons', 5),
      idea('top barber POS', 4)] }],
    ['a limit of zero', { ...base, limit: 0, keywords }],
    ['saved questions in other words', { ...base, saved: ['what is the best salon booking software 2025'], keywords }],
    ['names of the product left out', { ...base, keywords, brandTerms: ['salon', 'chairbook.example.com'] }],
    ['a question past 300 characters', { ...base, keywords: [idea('how ' + 'x'.repeat(297), 2), idea('how ' + 'y'.repeat(294), 1)] }],
    ['ties keep their order', { ...base, keywords: [idea('b salon app', 1), idea('a salon app', 1), idea('c salon app', 1)] }],
    ['a keyword that is the same question twice', { ...base, keywords: [idea('How to book?', 2), idea('how to book', 1)] }],
    ['nothing to suggest from', { ...base }],
    ['competitors only', { ...base, competitors: ['rival.example', 'other.example'] }],
    ['categories outside English', { ...base, language: 'ja', categories: ['予約'], competitors: ['rival.example'] }],
  ];
}

function findingCases() {
  const product = { name: 'Chairbook', hosts: ['chairbook.example.com'], repository: 'https://github.com/chairbook/app' };
  const competitors = ['rival.example', 'other.example.net'];
  const page = 'https://salon-notes.example.org/post';
  const html = (body) => '<html><head><title>t</title></head><body>' + body + '</body></html>';
  return [
    ['links and names', html('<p>We tried Chairbook and <a href="https://rival.example/start">Rival</a>.</p>'), page, product, competitors],
    ['three ways of quoting a link', html('<a href=https://chairbook.example.com/a>a</a><a href=\'https://other.example.net\'>b</a>'), page, product, competitors],
    ['an ampersand in a link', html('<a href="https://www.chairbook.example.com/?a=1&amp;b=2">x</a>'), page, product, []],
    ['a relative link resolves to the page site', html('<a href="/about">About</a>'), 'https://chairbook.example.com/blog', product, []],
    ['links that are not web links', html('<a href="mailto:hi@chairbook.example.com">m</a><a href="javascript:void(0)">j</a>'
      + '<a href="ftp://chairbook.example.com/">f</a>'), page, product, []],
    ['a link to a subdomain', html('<a href=https://app.chairbook.example.com/signup>Start</a>'), page, { ...product, name: null }, []],
    ['a repository and its pages', html('<a href="https://github.com/chairbook/app/issues">i</a>'), page, product, []],
    ['a repository with a query', html('<a href="https://github.com/chairbook/app?tab=readme">i</a>'), page, product, []],
    ['a repository with a fragment', html('<a href="https://github.com/chairbook/app#readme">i</a>'), page, product, []],
    ['a repository whose name only starts the same', html('<a href="https://github.com/chairbook/apples">x</a>'), page, product, []],
    ['a repository in capitals', html('<a href="https://GitHub.com/Chairbook/App">x</a>'), page, product, []],
    ['a name in a script, a style and a template', '<script>Chairbook rival.example</script><style>.Chairbook{}</style>'
      + '<template>Chairbook</template><noscript>Chairbook</noscript><p>Nothing here.</p>', page, product, competitors],
    ['a name inside a word', html('<p>Chairbooks and Chairbook-like apps</p>'), page, product, []],
    ['a name in an attribute counts', html('<img alt="Chairbook logo">'), page, product, []],
    ['a host named in the text', html('<p>See chairbook.example.com today.</p>'), page, { ...product, name: null }, competitors],
    ['a competitor host in the text', html('<p>Rival.example review</p>'), page, product, competitors],
    ['an escaped space between words', html('<p>Chair&nbsp;book and Chairbook&amp;co</p>'), page, product, []],
    ['the repository named without its scheme', html('<p>github.com/chairbook/app is open</p>'), page, { ...product, name: null, hosts: [] }, []],
    ['no product name', html('<p>Booking tips.</p>'), page, { name: null, hosts: [], repository: null }, []],
    ['a broken link', html('<a href="https://[broken">x</a><a href="http://rival.example">y</a>'), page, product, competitors],
    ['a link with spaces around the equals sign', html('<a href = "https://chairbook.example.com/">x</a>'), page, product, []],
    ['non-Latin names', html('<p>Мы выбрали Шербук.</p>'), page, { name: 'Шербук', hosts: [], repository: null }, []],
    ['a competitor linked through www', html('<a href="https://WWW.Rival.Example/x">r</a>'), page, product, competitors],
  ];
}

const pageIdAddresses = ['https://salon-notes.example.org/best', 'https://salon-notes.example.org/best#top',
  'https://salon-notes.example.org/best#a#b', 'https://salon-notes.example.org/best/', 'http://salon-notes.example.org/best',
  'https://salon-notes.example.org/caf%C3%A9', 'https://salon-notes.example.org/café', 'https://salon-notes.example.org/😀',
  'https://Salon-Notes.example.org/Best', 'https://salon-notes.example.org/best?utm_source=x', 'https://salon-notes.example.org/#',
  'https://例え.テスト/ページ'];

// The database the page ids were made on. Another version or another encoding could hash other bytes, so it is refused.
export const pageIdDatabase = { version: '19.0', encoding: 'UTF8', collation: 'C', package: 'PGlite 0.6.1' };

async function assertDatabase(database) {
  const query = "select current_setting('server_version') as version, current_setting('server_encoding') as encoding, "
    + 'datcollate as collation from pg_database where datname = current_database()';
  const { rows } = await database.query(query);
  const { version, encoding, collation } = rows[0];
  const same = version === pageIdDatabase.version && encoding === pageIdDatabase.encoding;
  if (!same || collation !== pageIdDatabase.collation) {
    throw new Error('The page ids were made on PostgreSQL ' + pageIdDatabase.version + ', not ' + version + ' ' + encoding + ' ' + collation + '.');
  }
}

// The id of a cited page is made in SQL (`buyer-questions.service.ts:448` cuts the address at "#", `:455` hashes it). The
// expression runs here on the old embedded database, the one the old server uses.
async function pageIds(tools, book) {
  const { PGlite } = await tools.old('apps/api/node_modules/@electric-sql/pglite/dist/index.js');
  const database = new PGlite();
  const from = 'apps/api/src/buyer-questions.service.ts';
  try {
    await assertDatabase(database);
    const pageId = async (url) => {
      const query = "select encode(sha256(convert_to(split_part($1, '#', 1), 'UTF8')), 'hex') as page_id";
      const { rows } = await database.query(query, [url]);
      return rows[0].page_id;
    };
    for (const url of pageIdAddresses) await book.run('page-id', from, pageId, [url], { note: 'the old SQL on the old embedded database' });
  } finally {
    await database.close();
  }
}

async function serviceHelpers(tools, book) {
  const service = await tools.old(serviceFile, hiddenOfService);
  const from = sourceOf(serviceFile);
  for (const value of [undefined, '90', '1', '365', '0', '366', '07', ' 7', '7.0', '1e2', '-1', 'abc', '', '9007199254740993']) {
    await book.run('cited-page-days', from, service.citedPageDays, value === undefined ? [] : [value]);
  }
  for (const value of [undefined, 'project', 'competitor', 'other', 'Other', '', 'all']) {
    await book.run('cited-page-owner', from, service.citedPageOwner, value === undefined ? [] : [value]);
  }
  const project = { name: 'Chairbook', domain: 'WWW.Chairbook.example.com' };
  const profiles = [undefined, { name: 'Chairbook App', websiteUrl: 'https://www.chairbook.test/home', repositoryUrl: 'https://github.com/chairbook/app' },
    { name: ' Chairbook ', websiteUrl: 'https://chairbook.example.com/', repositoryUrl: null }, { name: 'X', websiteUrl: 'not a url', repositoryUrl: null }];
  for (const profile of profiles) {
    await book.run('product-terms', from, service.productTerms, [project, profile]);
    await book.run('brand-terms', from, service.brandTerms, [project, profile]);
  }
  await book.run('present', from, service.present, [['  a ', 'a', null, undefined, '', 'b', ' b']]);
  for (const url of ['https://www.A.example/x', 'not a url', null, '']) await book.run('site-host-of', from, service.siteHostOf, [url]);
  for (const [options, question, brand, competitors] of [[{}, 'Which app?', 'Chairbook', ['rival.example', 'other.example']],
    [{ engine: 'x', prompt: 'old' }, 'Which app?', '', []]]) {
    await book.run('question-input', from, service.questionInput, [options, question, brand, competitors]);
  }
  const row = { url: 'https://salon-notes.example.org/best', page_id: 'f'.repeat(64), citations: 3, question_count: 2,
    questions: ['Which app?', 'Best app?'], engines: null, competing: null, owner: 'other', saved_competitor: null,
    first_cited_at: '2026-06-01T10:00:00.000Z', last_cited_at: '2026-06-02 10:00:00+00', title: null, run_id: 'run-1', observation: 0 };
  const check = { state: 'found', linksProduct: false, mentionsProduct: true, competitorsLinked: [], competitorsMentioned: ['rival.example'],
    checkedAt: '2026-06-03T00:00:00.000Z' };
  const view = (item, saved) => service.pageView(item, saved && { ...saved, checkedAt: new Date(saved.checkedAt) });
  for (const [item, saved] of [[row, undefined], [{ ...row, owner: 'competitor', competing: ['rival.example', 'b.example'] }, check],
    [{ ...row, owner: 'competitor', competing: null, saved_competitor: 'rival.example' }, undefined],
    [{ ...row, owner: 'competitor' }, undefined], [{ ...row, owner: 'project', engines: ['engine-a'] }, undefined],
    [{ ...row, url: 'https://例え.テスト/ページ' }, undefined]]) {
    await book.run('cited-page-view', from, view, [item, saved]);
  }
}

export async function questionRules(tools, book) {
  const rules = await tools.old(questionsFile);
  const from = sourceOf(questionsFile);
  for (const list of questionLists) await book.run('unique-questions', from, rules.uniqueQuestions, [list]);
  for (const text of ['  a  b  ', '\tq\n', '']) await book.run('question-text', from, rules.questionText, [text]);
  for (const value of competitorValues) await book.run('competitor-host', from, rules.competitorHost, [value]);
  await book.run('unique-competitors', from, rules.uniqueCompetitors, [competitorValues]);
  for (const [note, input] of suggestionCases()) await book.run('suggest-questions', from, rules.suggestQuestions, [input], { note });
  const kinds = ['mcp-server', 'ai-agent', 'library', 'cli', 'developer-tool', 'web-app', 'saas', 'api', 'dataset', 'plugin',
    'mobile-app', 'desktop-app', 'template'];
  for (const kind of kinds) {
    const input = { ...base, categories: ['Salon booking', 'Booking ' + kind.replace('-', ' ')], kind };
    await book.run('suggest-questions', from, rules.suggestQuestions, [input], { note: 'the noun of the kind ' + kind });
  }
  for (const [note, ...input] of findingCases()) await book.run('page-findings', from, rules.pageFindings, input, { note });
  book.add('question-limits', from, { input: [], output: rules.buyerQuestionLimits, note: 'the constants of the module' });
  await serviceHelpers(tools, book);
  await pageIds(tools, book);
}
