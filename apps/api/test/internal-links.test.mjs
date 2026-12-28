import assert from 'node:assert/strict';
import { test } from 'node:test';
import { linkedPages, pageKey, suggestLinks, termsOf } from '../dist/internal-links.js';

const pages = [
  { url: 'https://slotwise.example.com/guides/salon-no-shows', title: null, clicks: 3 },
  { url: 'https://slotwise.example.com/pricing', title: 'Pricing for salons', clicks: 90 },
  { url: 'https://slotwise.example.com/blog/deposit-policy/', title: 'A deposit policy that cuts no-shows', clicks: 12 },
  { url: 'https://slotwise.example.com/about', title: 'About us', clicks: 400 },
  { url: 'https://slotwise.example.com/guides/salon-no-shows#faq', title: 'Duplicate', clicks: 1 },
];

test('topics keep the words that say what a page covers', () => {
  assert.deepEqual([...termsOf('How to cut salon no-shows in 2026: the best guides on policies')], ['cut', 'salon', 'show', 'policy']);
});

test('suggestions rank shared words, then clicks, and skip linked, repeated or unrelated pages', () => {
  const topic = 'salon no-shows deposit policy';
  const all = suggestLinks(topic, pages, new Set());
  assert.deepEqual(all.map(page => [page.url, page.shared]), [
    ['https://slotwise.example.com/blog/deposit-policy/', ['deposit', 'policy', 'show']],
    ['https://slotwise.example.com/guides/salon-no-shows', ['salon', 'show']],
    ['https://slotwise.example.com/pricing', ['salon']],
  ]);
  const skip = linkedPages('See [our guide](/guides/salon-no-shows/) and [pricing](https://SLOTWISE.example.com/pricing#plans).',
    'https://slotwise.example.com/blog/new-article');
  const rest = suggestLinks(topic, pages, skip);
  assert.deepEqual(rest.map(page => page.url), ['https://slotwise.example.com/blog/deposit-policy/']);
  assert.equal(suggestLinks(topic, pages, new Set(), 1).length, 1);
  assert.equal(pageKey('mailto:hello@slotwise.example.com'), null);
  assert.equal(pageKey('https://slotwise.example.com/a/%E0%A4%A'), 'slotwise.example.com/a/%E0%A4%A');
});
