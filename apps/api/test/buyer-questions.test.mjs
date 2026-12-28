import assert from 'node:assert/strict';
import { test } from 'node:test';

const { competitorHost, pageFindings, suggestQuestions, uniqueCompetitors, uniqueQuestions } =
  await import('../dist/buyer-questions.js');

const idea = (keyword, score, volume = null) => ({ keyword, score, volume, runId: 'run-1' });
const base = {
  keywords: [], categories: [], kind: null, competitors: [], brandTerms: [], saved: [], language: 'en', limit: 15,
};

test('keeps the first wording of each question', () => {
  const kept = uniqueQuestions(['  Which salon  booking app is best? ', 'which salon booking app is best', 'Best in 2026?',
    'Best in 2027?', '???']);
  assert.deepEqual(kept, ['Which salon booking app is best?', 'Best in 2026?']);
});

test('reads a competitor as its site host', () => {
  assert.equal(competitorHost('https://www.Acme.com/pricing'), 'acme.com');
  assert.equal(competitorHost('book.example.co.uk'), 'book.example.co.uk');
  assert.equal(competitorHost('not a site'), null);
  assert.equal(competitorHost('localhost'), null);
  assert.deepEqual(uniqueCompetitors(['acme.com', 'www.acme.com', 'https://rival.example.com']),
    ['acme.com', 'rival.example.com']);
});

test('suggests questions without the product name, question-shaped keywords first', () => {
  const suggestions = suggestQuestions({ ...base,
    keywords: [idea('salon booking software', 9, 1300), idea('how to reduce salon no-shows', 2, 480),
      idea('slotwise pricing', 20, 90)],
    categories: ['Salon booking'], kind: 'saas', competitors: ['acme.com'], brandTerms: ['Slotwise'] });
  assert.deepEqual(suggestions.map(item => item.question), [
    'How to reduce salon no-shows?',
    'What is the best salon booking software?',
    'What are the best alternatives to acme.com?',
  ]);
  assert.deepEqual(suggestions.map(item => item.source), ['keyword', 'category', 'competitor']);
  assert.equal(suggestions[0].runId, 'run-1');
  assert.equal(suggestions[0].volume, 480);
});

test('skips questions already saved and stops at the limit', () => {
  const suggestions = suggestQuestions({ ...base, limit: 1, saved: ['What is the best CRM for salons?'],
    keywords: [idea('best CRM for salons', 5), idea('top barber POS', 4)] });
  assert.deepEqual(suggestions.map(item => item.question), ['What is the best barber POS?']);
});

test('keeps the query as typed outside English', () => {
  const suggestions = suggestQuestions({ ...base, language: 'fr', categories: ['Réservation'],
    competitors: ['acme.com'], keywords: [idea('logiciel de réservation salon', 3)] });
  assert.deepEqual(suggestions.map(item => item.question), ['Logiciel de réservation salon']);
});

test('finds links and mentions of the product and its competitors on a page', () => {
  const html = '<html><head><style>.slotwise{}</style><script>var acme = "rival.example.com"</script></head><body>'
    + '<p>We tried Slotwise and <a href="https://acme.com/start">Acme</a>.</p>'
    + '<a href="/about">About</a><a href="https://github.com/slotwise/app/issues">Issues</a></body></html>';
  const product = { name: 'Slotwise', hosts: ['slotwise.example.com'], repository: 'https://github.com/slotwise/app' };
  const found = pageFindings(html, 'https://blog.example.org/post', product, ['acme.com', 'rival.example.com']);
  assert.deepEqual(found, { linksProduct: true, mentionsProduct: true, competitorsLinked: ['acme.com'],
    competitorsMentioned: [] });
  const quiet = pageFindings('<p>Booking tips for salons.</p>', 'https://blog.example.org/post', product, ['acme.com']);
  assert.deepEqual(quiet, { linksProduct: false, mentionsProduct: false, competitorsLinked: [],
    competitorsMentioned: [] });
});

test('counts a link to a subdomain of the product site', () => {
  const html = '<a href=https://app.slotwise.example.com/signup>Start</a>';
  const product = { name: null, hosts: ['slotwise.example.com'], repository: null };
  assert.equal(pageFindings(html, 'https://news.example.net/', product, []).linksProduct, true);
});

test('does not count a repository whose name only starts the same', () => {
  const html = '<a href="https://github.com/slotwise/apples">Apples</a>';
  const product = { name: null, hosts: ['slotwise.example.com'], repository: 'https://github.com/slotwise/app' };
  assert.equal(pageFindings(html, 'https://news.example.net/', product, []).linksProduct, false);
});
