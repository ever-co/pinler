// SPDX-License-Identifier: Apache-2.0
import type { BuyerQuestionRoute } from '@ever-pinler/runtime-api-client/api';
import { beforeAll, expect, test } from 'vitest';
import { linesOf, pageRange } from './lines.ts';
import {
  basisLine,
  competitorsLine,
  listProblem,
  pausedLine,
  removalLine,
  scheduledRemovals,
  withAdded,
} from './questions.ts';
import { mentionsTexts } from './texts/texts.ts';

beforeAll(() => mentionsTexts.load());

const route = (enabled: boolean): BuyerQuestionRoute => ({
  watchId: 'w',
  providerId: 'live',
  engine: null,
  model: null,
  scheduleId: 's',
  intervalMinutes: 20160,
  enabled,
  nextRunAt: null,
});
const many = (count: number, make: (place: number) => string) => Array.from({ length: count }, (_one, place) => make(place));

test('reads one item per line without blank lines', () => {
  expect(linesOf(' Which app is best? \r\n\n  \nHow do I cut no-shows?')).toEqual(['Which app is best?', 'How do I cut no-shows?']);
  expect(linesOf('')).toEqual([]);
});

test('removing a question asked on a schedule says saving pauses it', () => {
  const questions = [
    { question: 'Which salon booking app is best?', routes: [route(true)] },
    { question: 'How do I cut salon no-shows?', routes: [route(false), route(true)] },
    { question: 'Which salon app sends reminders?', routes: [route(false)] },
    { question: 'What does salon software cost?', routes: [] },
  ];
  const saved = { questions };
  expect(scheduledRemovals(saved, ['  Which salon   booking app is best? '])).toBe(1);
  expect(scheduledRemovals(saved, [])).toBe(2);
  expect(scheduledRemovals(saved, questions.map((item) => item.question))).toBe(0);
  expect(removalLine(1)).toBe('You removed a question that is asked on a schedule. Saving pauses its schedules.');
  expect(removalLine(2)).toBe('You removed 2 questions that are asked on a schedule. Saving pauses their schedules.');
  expect(pausedLine(1)).toBe('Paused 1 schedule of the questions you removed.');
  expect(pausedLine(3)).toBe('Paused 3 schedules of the questions you removed.');
});

test('a list that is too long says how many entries to remove', () => {
  const sites = many(10, (place) => `rival-${place}.example`);
  expect(listProblem(many(50, (place) => `Question ${place}?`), sites)).toBeUndefined();
  expect(listProblem(many(52, (place) => `Question ${place}?`), sites)).toBe('Keep 50 questions at most: remove 2.');
  expect(listProblem([], [...sites, 'one.example'])).toBe('Name 10 competitors at most: remove 1.');
  expect(listProblem(['a'.repeat(300)], [])).toBeUndefined();
  expect(listProblem(['a'.repeat(301)], [])).toBe(
    `Keep each question to 300 characters. This one is longer: "${'a'.repeat(60)}…"`,
  );
});

test('a picked suggestion joins the list once, whatever its case', () => {
  expect(withAdded(['Which app is best?'], ['which  app is BEST?', 'How do I cut no-shows?'])).toBe(
    'Which app is best?\nHow do I cut no-shows?',
  );
  expect(basisLine({ source: 'keyword', basis: 'salon booking' })).toBe('From keyword research: salon booking');
  expect(basisLine({ source: 'category', basis: 'Scheduling' })).toBe('From a product category: Scheduling');
  expect(basisLine({ source: 'competitor', basis: 'rival.example' })).toBe('From a competitor: rival.example');
});

test('the saved list names what the answers are read against', () => {
  expect(competitorsLine(['rival.example', 'bookfast.example'])).toBe('Read against rival.example, bookfast.example.');
  expect(competitorsLine([])).toBe('No competitors named. Name their sites to see which cited pages favor them.');
});

test('a page range counts from one', () => {
  expect(pageRange({ offset: 20, total: 45 }, 20)).toBe('21–40 of 45');
  expect(pageRange({ offset: 0, total: 0 }, 0)).toBe('');
});
