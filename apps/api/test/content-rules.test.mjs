import assert from 'node:assert/strict';
import { test } from 'node:test';
import { firstMention, headlineFor, mentions, slugFor, suggestionScore, textKey } from '../dist/content-rules.js';

test('headlines that differ only by a year, case or punctuation share a text key', () => {
  assert.equal(textKey('Best CRM for Startups (2025)'), textKey('best crm for startups 2026'));
  assert.equal(textKey('Best CRM for Startups'), textKey('Best CRM for startups, 2026!'));
  assert.notEqual(textKey('Best CRM for startups'), textKey('Best CRM for agencies'));
  assert.equal(textKey('2026'), '');
});

test('slugs keep Latin letters and digits only', () => {
  assert.equal(slugFor('Café menus: 7 ideas for 2026!'), 'cafe-menus-7-ideas-for-2026');
  assert.equal(slugFor('日本語のタイトル'), '');
  assert.equal(slugFor('a'.repeat(99) + ' b c'), 'a'.repeat(99));
});

test('a mention matches whole words, domains included', () => {
  assert.equal(mentions('What AI said about pricing', 'ai'), true);
  assert.equal(mentions('What she said about pricing', 'ai'), false);
  assert.equal(mentions('Acme.com review for 2026', 'acme.com'), true);
  assert.equal(mentions('Acme Corp review', 'acme.com'), false);
  assert.equal(firstMention('Compare Acme and Globex plans', ['Initech', 'Globex']), 'Globex');
  assert.equal(firstMention('Compare plans', ['', '  ']), null);
});

test('a first headline follows the query and its intent', () => {
  assert.equal(headlineFor('how to clean a cast iron pan', 'informational', 'en'), 'How to clean a cast iron pan');
  assert.equal(headlineFor('what is a booking widget', 'informational', 'en'), 'What is a booking widget?');
  assert.equal(headlineFor('calendly vs  acuity', 'commercial', 'en-GB'),
    'Calendly vs acuity: differences and how to choose');
  assert.equal(headlineFor('best scheduling apps', 'commercial', 'en'), 'Best scheduling apps, compared');
  assert.equal(headlineFor('scheduling software', 'commercial', 'en'),
    'Scheduling software: what to compare before you choose');
  assert.equal(headlineFor('buy salon software', 'transactional', 'en'), 'Buy salon software: options and what to check');
  assert.equal(headlineFor('appointment reminders', null, 'en'), 'Appointment reminders: a practical guide');
  assert.equal(headlineFor('logiciel de rendez-vous', 'commercial', 'fr'), 'Logiciel de rendez-vous');
});

test('suggestions favour volume against difficulty and competitor gaps', () => {
  const plain = suggestionScore({ kind: 'keyword', volume: 900, difficulty: 20 });
  const gap = suggestionScore({ kind: 'keyword-gap', volume: 900, difficulty: 20 });
  const hard = suggestionScore({ kind: 'keyword', volume: 900, difficulty: 80 });
  const unknown = suggestionScore({ kind: 'keyword-suggestion', volume: null, difficulty: null });
  assert.equal(plain, 30);
  assert.equal(gap, 45);
  assert.equal(hard, 10);
  assert.ok(unknown < hard);
});
