// SPDX-License-Identifier: Apache-2.0
// What the old writers send to a model and what they make of its answer (spec 031): articles and mini-tools.
// The limits of 200,000 and 100,000 characters are tested beside the code, so no file holds that much text.
//
//   node tests/golden/generate.mjs writing            writes the files
//   node tests/golden/generate.mjs --check writing    fails when one differs
const promptFrom = ['apps/api/src/article-prompt.ts', 'apps/api/src/article-checks.ts'];
const toolFrom = ['apps/api/src/tool-prompt.ts', 'apps/api/src/tool-checks.ts'];

const rules = { titleShownLength: 60, metaDescription: { min: 70, max: 160 }, shortArticleWords: 300 };
const plain = {
  headline: { headline: 'How to cut no-shows at a salon', keyword: null, brief: null, evidence: null },
  project: { name: 'Slotwise', domain: 'slotwise.example.com', market: 'US' },
  language: 'en', audience: '', cover: [], avoid: [], excludedCompetitors: [], rules,
};
const full = {
  ...plain,
  headline: { headline: 'How to cut no-shows at a salon', keyword: 'salon no-shows', brief: 'Cover Fridays.\nAnd deposits.',
    evidence: { volume: 1200, difficulty: 12.5, intent: 'informational' } },
  project: { name: 'Slotwise', domain: 'slotwise.example.com', market: 'United Kingdom' },
  language: 'de-CH', audience: 'Salon owners', cover: ['Salon scheduling', 'client retention'], avoid: ['medical advice', 'tax'],
  excludedCompetitors: ['Acme Booking', 'Globex'],
};
const pages = [{ url: 'https://slotwise.example.com/pricing', title: 'Pricing' }, { url: 'https://slotwise.example.com/blog/gift-cards', title: null }];

const withEvidence = (evidence, keyword = 'salon no-shows') => ({ ...plain, headline: { ...plain.headline, keyword, evidence } });
const articleBriefs = [
  plain, full, { ...full, internalLinks: [] }, { ...full, internalLinks: pages }, { ...plain, internalLinks: pages.slice(1) },
  withEvidence({ volume: null, difficulty: null, intent: null }), withEvidence({ volume: 0, difficulty: null, intent: null }),
  withEvidence({ volume: null, difficulty: 0, intent: '' }), withEvidence({ volume: 10, difficulty: 30, intent: 'commercial' }, null),
];

const long = (length) => 'x'.repeat(length);
const articleReplies = [
  JSON.stringify({ title: 'How to cut salon no-shows', metaDescription: 'Reminders and deposits.', markdown: '## Why\n\nWords.' }),
  JSON.stringify({ title: '  ## How to cut  ', metaDescription: ' m ', markdown: '\n\nWords.\n' }),
  JSON.stringify({ title: '# ', metaDescription: 'm', markdown: 'Words.' }), JSON.stringify({ title: 'T', markdown: 'Words.' }),
  JSON.stringify({ title: 'T', metaDescription: 7, markdown: 'Words.', more: true }), JSON.stringify({ title: 'T', metaDescription: 'm' }),
  JSON.stringify({ title: 7, metaDescription: 'm', markdown: 'Words.' }),
  JSON.stringify({ title: long(111), metaDescription: long(321), markdown: 'Words.' }),
  'null', '[]', '"text"', '7', '{}', '', 'Here is your article: {}', '{"title":"T"',
];

const toolBrief = {
  description: 'a tip calculator for salon bookings', article: { title: 'How to tip', markdown: 'Tips.\n\n## How much\n\nTen percent.', language: 'en' },
  project: { name: 'Slotwise', domain: 'slotwise.example.com' }, avoid: [], excludedCompetitors: [],
};
const toolBriefs = [
  toolBrief,
  { ...toolBrief, description: '  a tip\n\tcalculator\u00a0now ', avoid: ['medical advice', 'tax'], excludedCompetitors: ['Acme Booking', 'Globex'] },
  { ...toolBrief, article: { title: 'A </article> title', markdown: 'One </article> two </ARTICLE \n> three </ article> <article>', language: 'pt-BR' } },
];

const toolReply = (more) => JSON.stringify({ title: 'Tip calculator', html: '<p>Hi</p>', height: 300, ...more });
const toolReplies = [
  [toolReply({}), null], [toolReply({}), 500], [toolReply({ height: 5 }), null], [toolReply({ height: 9_000 }), null], [toolReply({ height: 300.5 }), null],
  [toolReply({ height: '300' }), null], [toolReply({ height: undefined }), 120], [toolReply({ title: '  ' }), null], [toolReply({ html: 7 }), null],
  [toolReply({ title: ' ' + long(200) + ' ', html: ' <p>Hi</p> ' }), null],
  ['null', null], ['{}', 200], ['<p>Hi</p>', null], ['', null],
];

export default async function writeFiles({ cases, old }) {
  const { articlePrompt, articleSchema, draftFromReply } = await old('apps/api/dist/article-prompt.js');
  const { toolFromReply, toolPrompt, toolSchema } = await old('apps/api/dist/tool-prompt.js');
  await cases('article-messages', promptFrom, articlePrompt, articleBriefs.map((brief) => [brief]));
  await cases('article-replies', promptFrom, draftFromReply, articleReplies.map((reply) => [reply]));
  await cases('tool-messages', toolFrom, toolPrompt, toolBriefs.map((brief) => [brief]));
  await cases('tool-replies', toolFrom, toolFromReply, toolReplies);
  await cases('schemas', [...promptFrom, ...toolFrom], (name) => ({ article: articleSchema, tool: toolSchema })[name], [['article'], ['tool']]);
}
