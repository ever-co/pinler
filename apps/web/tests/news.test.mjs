import assert from 'node:assert/strict';
import { test } from 'node:test';
import { defaultNewsQuery, newsOptionsPath, sourcedHeadlinesPath, storyFacts, storyRefusal } from '../src/lib/news.ts';

test('the news search runs on the first topic the site covers, or on the project name', () => {
  assert.equal(defaultNewsQuery([' ', ' salon no-shows '], 'Slotwise'), 'salon no-shows');
  assert.equal(defaultNewsQuery([], 'Slotwise'), 'Slotwise');
});

test('a story shows its publisher and day, and why it cannot be planned', () => {
  assert.equal(storyFacts({ publisher: 'Example News', publishedAt: '2026-12-07T23:30:00Z' }), 'Example News · Dec 7, 2026');
  assert.equal(storyFacts({ publisher: null, publishedAt: 'yesterday' }), '');
  assert.equal(storyRefusal({ excludedCompetitor: 'Acme Salons', headlineId: null }),
    'From or about Acme Salons, which the content settings exclude.');
  assert.equal(storyRefusal({ excludedCompetitor: null, headlineId: 'h1' }), 'Already in the writing queue.');
  assert.equal(storyRefusal({ excludedCompetitor: null, headlineId: null }), null);
});

test('the news paths address the project and the search', () => {
  assert.equal(newsOptionsPath('p1', 'r 1'), 'projects/p1/content/news-options?run=r%201');
  assert.equal(sourcedHeadlinesPath('p1'), 'projects/p1/content/sourced-headlines');
});
