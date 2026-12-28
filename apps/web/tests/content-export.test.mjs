import assert from 'node:assert/strict';
import { test } from 'node:test';
import { articleRows, contentExportPath, exportFileName, keywordRows, publishingRows } from '../src/lib/content-export.ts';
import { toCsv } from '../src/lib/export.ts';

const articlesCsv = document => toCsv(articleRows(document));
const keywordsCsv = document => toCsv(keywordRows(document));
const publishingCsv = document => toCsv(publishingRows(document));

const version = { id: 'v1', revision: 1, title: 'Cut no-shows', slug: 'cut-no-shows', metaDescription: 'Why clients miss',
  markdown: 'Text', sources: [], cover: null, origin: 'manual', contentHash: 'a'.repeat(64), createdAt: '2026-12-01T09:00:00.000Z' };
const document = {
  format: 'pinler-content-export',
  version: 1,
  exportedAt: '2026-12-08T09:30:00.000Z',
  project: { id: 'p1', name: 'Slotwise', domain: 'slotwise.example.com', market: 'US', language: 'en' },
  settings: {},
  headlines: [
    { id: 'h1', headline: 'Cut no-shows', slug: 'cut-no-shows', brief: null, keyword: 'salon no-shows', origin: 'suggested',
      evidence: { runId: 'r1', kind: 'keyword', keyword: 'salon no-shows', volume: 880, difficulty: 21, intent: 'informational' },
      state: 'written', prioritized: true, scheduledAt: '2026-12-01T08:00:00.000Z', decidedAt: '2026-12-01T08:00:00.000Z',
      createdAt: '2026-11-30T08:00:00.000Z', updatedAt: '2026-12-01T09:00:00.000Z' },
    { id: 'h2', headline: '=HYPERLINK("https://bad.example")', slug: 'bad', brief: null, keyword: null, origin: 'added',
      evidence: null, state: 'declined', prioritized: false, scheduledAt: null, decidedAt: '2026-12-02T08:00:00.000Z',
      createdAt: '2026-12-02T08:00:00.000Z', updatedAt: '2026-12-02T08:00:00.000Z' },
  ],
  articles: [{ ...version, id: 'a1', headlineId: 'h1', revision: 2, sources: ['https://one.example', 'https://two.example'],
    language: 'en', checks: [], state: 'approved', approvedAt: '2026-12-02T09:00:00.000Z', publishedRevision: 2,
    publishedAt: '2026-12-02T10:00:00.000Z', updatedAt: '2026-12-02T09:00:00.000Z',
    versions: [version, { ...version, id: 'v2', revision: 2 }] }],
  publishing: [{ articleId: 'a1', channel: 'wordpress', target: 'https://blog.slotwise.example.com',
    event: 'article.published', revision: 2, state: 'sent', address: 'https://blog.slotwise.example.com/cut-no-shows/',
    error: null, attempts: 1, createdAt: '2026-12-02T10:00:00.000Z', sentAt: '2026-12-02T10:00:05.000Z' }],
  indexing: [],
  searchPerformance: [],
};
const lines = csv => csv.replace(/^﻿/, '').trimEnd().split('\r\n');

test('the export belongs to the project and its files are named for the site and the day', () => {
  assert.equal(contentExportPath('p1'), 'projects/p1/content/export');
  assert.equal(exportFileName(document, 'content', 'json'), 'slotwise.example.com-content-2026-12-08.json');
  assert.equal(exportFileName(document, 'publishing', 'csv'), 'slotwise.example.com-publishing-2026-12-08.csv');
});

test('the articles table has one row per article with its keyword and how many versions it has', () => {
  const [header, row] = lines(articlesCsv(document));
  assert.ok(articlesCsv(document).startsWith('﻿'));
  assert.equal(header.split(',')[3], '"keyword"');
  assert.equal(row, ['a1', 'Cut no-shows', 'cut-no-shows', 'salon no-shows', 'approved', '2', '2', '2026-12-02T10:00:00.000Z',
    '2026-12-02T09:00:00.000Z', 'en', 'manual', 'Why clients miss', 'https://one.example https://two.example', '', '2',
    '2026-12-01T09:00:00.000Z', '2026-12-02T09:00:00.000Z'].map(cell => '"' + cell + '"').join(','));
});

test('the keywords table keeps every headline and cannot be read as a spreadsheet formula', () => {
  const [, kept, declined] = lines(keywordsCsv(document));
  assert.match(kept, /^"h1","Cut no-shows","cut-no-shows","salon no-shows","written","suggested","true","880","21","informational","","","r1",/);
  assert.match(declined, /^"h2","'=HYPERLINK\(""https:\/\/bad\.example""\)","bad","","declined","added","false"/);
});

test('the publishing table names the article each sending was for', () => {
  const [header, row] = lines(publishingCsv(document));
  assert.equal(header, '"created_at","sent_at","article_id","article_title","channel","target","event","revision","state","address","attempts","error"');
  assert.equal(row, '"2026-12-02T10:00:00.000Z","2026-12-02T10:00:05.000Z","a1","Cut no-shows","wordpress",'
    + '"https://blog.slotwise.example.com","article.published","2","sent","https://blog.slotwise.example.com/cut-no-shows/","1",""');
});
