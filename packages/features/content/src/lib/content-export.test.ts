// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { articleRows, type ContentTables, exportFileName, keywordRows, publishingRows } from './content-export.ts';

const tables: ContentTables = {
  headlines: [
    {
      id: 'h1',
      headline: 'Cut no-shows',
      slug: 'cut-no-shows',
      keyword: 'salon no-shows',
      origin: 'suggested',
      evidence: { runId: 'r1', kind: 'keyword', keyword: 'salon no-shows', volume: 880, difficulty: 21, intent: 'informational' },
      state: 'written',
      prioritized: true,
      scheduledAt: '2026-12-01T08:00:00.000Z',
      decidedAt: '2026-12-01T08:00:00.000Z',
      createdAt: '2026-11-30T08:00:00.000Z',
    },
    {
      id: 'h2',
      headline: '=HYPERLINK("https://bad.example")',
      slug: 'bad',
      keyword: null,
      origin: 'added',
      evidence: null,
      state: 'declined',
      prioritized: false,
      scheduledAt: null,
      decidedAt: '2026-12-02T08:00:00.000Z',
      createdAt: '2026-12-02T08:00:00.000Z',
    },
  ],
  articles: [
    {
      id: 'a1',
      headlineId: 'h1',
      title: 'Cut no-shows',
      slug: 'cut-no-shows',
      state: 'approved',
      revision: 2,
      publishedRevision: 2,
      publishedAt: '2026-12-02T10:00:00.000Z',
      approvedAt: '2026-12-02T09:00:00.000Z',
      language: 'en',
      origin: 'manual',
      metaDescription: 'Why clients miss',
      sources: ['https://one.example', 'https://two.example'],
      cover: null,
      versions: [{ revision: 1 }, { revision: 2 }],
      createdAt: '2026-12-01T09:00:00.000Z',
      updatedAt: '2026-12-02T09:00:00.000Z',
    },
  ],
  publishing: [
    {
      articleId: 'a1',
      channel: 'wordpress',
      target: 'https://blog.slotwise.example.com',
      event: 'article.published',
      revision: 2,
      state: 'sent',
      address: 'https://blog.slotwise.example.com/cut-no-shows/',
      error: null,
      attempts: 1,
      createdAt: '2026-12-02T10:00:00.000Z',
      sentAt: '2026-12-02T10:00:05.000Z',
    },
  ],
};

test('the files of an export are named for the site and the day', () => {
  const origin = { exportedAt: '2026-12-08T09:30:00.000Z', project: { domain: 'slotwise.example.com' } };
  expect(exportFileName(origin, 'content', 'json')).toBe('slotwise.example.com-content-2026-12-08.json');
  expect(exportFileName(origin, 'publishing', 'csv')).toBe('slotwise.example.com-publishing-2026-12-08.csv');
});

const columnsOf = ([heading]: readonly (readonly unknown[])[]) => heading?.join(', ');

test('the articles table has one row per article with its keyword and how many versions it has', () => {
  const rows = articleRows(tables);
  expect(columnsOf(rows)).toBe(
    'article_id, title, slug, keyword, state, revision, published_revision, published_at, approved_at, language, origin, ' +
      'meta_description, sources, cover_image, versions, created_at, updated_at',
  );
  const cells = ['a1', 'Cut no-shows', 'cut-no-shows', 'salon no-shows', 'approved', 2, 2, '2026-12-02T10:00:00.000Z'];
  const about = ['2026-12-02T09:00:00.000Z', 'en', 'manual', 'Why clients miss', 'https://one.example https://two.example', undefined, 2];
  expect(rows.slice(1)).toEqual([[...cells, ...about, '2026-12-01T09:00:00.000Z', '2026-12-02T09:00:00.000Z']]);
});

test('a cover stands in the table by its address', () => {
  const [article] = tables.articles;
  if (!article) throw new Error('The sample has an article.');
  const url = 'https://images.example.com/chair.jpg';
  const [heading, row] = articleRows({ ...tables, articles: [{ ...article, cover: { url } }] });
  expect(row?.[heading?.indexOf('cover_image') ?? -1]).toBe(url);
});

test('the keywords table keeps every headline and cannot be read as a spreadsheet formula', () => {
  const [heading, kept, declined] = keywordRows(tables);
  expect(heading?.join(', ')).toBe(
    'headline_id, headline, slug, keyword, state, origin, prioritized, monthly_searches, difficulty, intent, competitor, ' +
      'competitor_position, research_run_id, scheduled_at, decided_at, created_at',
  );
  const facts = ['written', 'suggested', 'true', 880, 21, 'informational', undefined, undefined, 'r1'];
  const days = ['2026-12-01T08:00:00.000Z', '2026-12-01T08:00:00.000Z', '2026-11-30T08:00:00.000Z'];
  expect(kept).toEqual(['h1', 'Cut no-shows', 'cut-no-shows', 'salon no-shows', ...facts, ...days]);
  // As a text, so the file puts a sign before it that keeps it from running.
  expect(declined?.slice(0, 7)).toEqual(['h2', '=HYPERLINK("https://bad.example")', 'bad', null, 'declined', 'added', 'false']);
});

test('the publishing table names the article each sending was for', () => {
  const rows = publishingRows(tables);
  expect(columnsOf(rows)).toBe(
    'created_at, sent_at, article_id, article_title, channel, target, event, revision, state, address, attempts, error',
  );
  const sent = ['2026-12-02T10:00:00.000Z', '2026-12-02T10:00:05.000Z', 'a1', 'Cut no-shows', 'wordpress', 'https://blog.slotwise.example.com'];
  expect(rows.slice(1)).toEqual([[...sent, 'article.published', 2, 'sent', 'https://blog.slotwise.example.com/cut-no-shows/', 1, null]]);
});

test('an empty project gives tables with their columns alone', () => {
  const none: ContentTables = { headlines: [], articles: [], publishing: [] };
  expect([articleRows(none), keywordRows(none), publishingRows(none)].map(({ length }) => length)).toEqual([1, 1, 1]);
});
