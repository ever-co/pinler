import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  importLine, languageLine, languageList, languageProblem, movedLine, prospectName, prospectsQuery, reasonKinds,
  refreshLine, targetingKinds,
} from '../src/lib/prospects.ts';

const reading = (change) => ({ state: 'found', linksProduct: false, mentionsProduct: false, competitorsLinked: [],
  competitorsMentioned: [], language: 'en', checkedAt: '2026-12-08T12:00:00.000Z', ...change });
const prospect = (change) => ({ id: 'p', address: 'https://blog.example.org/best-tools', host: 'blog.example.org',
  site: false, title: null, state: 'open', skipReason: null, reasons: [], reading: null, createdAt: '', updatedAt: '',
  ...change });

test('a search for prospects says what it found, or where prospects come from', () => {
  assert.equal(refreshLine({ added: 4, updated: 0, leftOut: 0 }), 'Found 4 new prospects.');
  assert.equal(refreshLine({ added: 1, updated: 1, leftOut: 2 }),
    'Found 1 new prospect. 1 known prospect has a new reason or reading. Skipped 2 open prospects your targeting leaves out.');
  assert.match(refreshLine({ added: 0, updated: 0, leftOut: 0 }), /^No new prospects\. Pinler finds them in/);
});

test('an import says what was added and what was refused', () => {
  assert.equal(importLine({ added: 2, updated: 1, refused: [] }), 'Added 2 prospects. 1 address was already a prospect.');
  assert.equal(importLine({ added: 0, updated: 0, refused: [{ line: 'x', reason: 'Not a web address.' }] }),
    'Refused 1 line:');
  assert.equal(importLine({ added: 0, updated: 0, refused: [] }), 'Nothing to import.');
});

test('the targeting offers every reason but the one that follows a reading, and the filter offers them all', () => {
  assert.deepEqual(targetingKinds, ['cited', 'link-gap', 'ranking-list', 'imported']);
  assert.deepEqual(reasonKinds, ['cited', 'leaves-you-out', 'link-gap', 'ranking-list', 'imported']);
});

test('languages are typed as codes, with commas or spaces', () => {
  assert.deepEqual(languageList(' EN, fr  de,,en '), ['en', 'fr', 'de']);
  assert.deepEqual(languageList(''), []);
  assert.equal(languageProblem(['en', 'fr']), null);
  assert.match(languageProblem(['en', 'english']), /"english" is not one/);
  assert.equal(languageProblem(Array.from({ length: 21 }, (_, index) => 'a' + String.fromCharCode(97 + index))),
    'Keep 20 languages at most.');
});

test('a reading says its language', () => {
  assert.equal(languageLine(reading({})), 'Written in en.');
  assert.equal(languageLine(reading({ language: null })), null);
  assert.equal(languageLine(reading({ state: 'gone' })), null);
});

test('a prospect that changes state says where it went', () => {
  assert.equal(movedLine(prospect({ state: 'shortlisted', title: 'Best tools' })),
    'Shortlisted Best tools. It is under Shortlisted now.');
  assert.equal(movedLine(prospect({ state: 'skipped' })), 'Skipped blog.example.org/best-tools. It is under Skipped now.');
  assert.equal(movedLine(prospect({ state: 'open' })), 'Reopened blog.example.org/best-tools. It is under Open now.');
});

test('a prospect reads as its title, its site or its address', () => {
  assert.equal(prospectName(prospect({ title: 'Best tools' })), 'Best tools');
  assert.equal(prospectName(prospect({ site: true, address: 'https://example.org/', host: 'example.org' })), 'example.org');
  assert.equal(prospectName(prospect({})), 'blog.example.org/best-tools');
  assert.equal(prospectsQuery('open', '', 20, 40), 'state=open&limit=20&offset=40');
  assert.equal(prospectsQuery('skipped', 'link-gap', 20, 0), 'state=skipped&limit=20&offset=0&reason=link-gap');
});
