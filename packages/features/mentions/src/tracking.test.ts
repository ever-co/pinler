// SPDX-License-Identifier: Apache-2.0
import type { BuyerQuestionRoute, ConnectionsInputField, ConnectionsProvider } from '@ever-pinler/runtime-api-client/api';
import { beforeAll, expect, test } from 'vitest';
import { mentionsTexts } from './texts/texts.ts';
import {
  canConfirm,
  confirmLabel,
  costLine,
  intervalName,
  intervalOf,
  intervalWords,
  isApplied,
  liveAnswerRoutes,
  optionsOf,
  previewLine,
  routeFields,
  routeLine,
  trackedLine,
  trackingIntervals,
  usualInterval,
} from './tracking.ts';

beforeAll(() => mentionsTexts.load());

const field = (name: string, change: Partial<ConnectionsInputField> = {}): ConnectionsInputField => ({
  name,
  label: name,
  type: 'text',
  ...change,
});
const answers = (fields: ConnectionsInputField[], sampleFields?: string[]) => ({
  answers: { description: '', fields, ...(sampleFields ? { sampleFields } : {}) },
});
const provider = (change: Partial<ConnectionsProvider>): ConnectionsProvider => ({
  id: 'live',
  name: 'Live',
  kind: 'answers',
  summary: '',
  enabled: true,
  configured: true,
  capabilities: ['answers'],
  credentialFields: [],
  operations: {},
  ...change,
});
const preview = { toTrack: 2, toUpdate: 0, alreadyTracked: 0, runsPer30Days: 4 };
const done = [{ question: 'Which salon booking app is best?', watchId: 'w', scheduleId: 's' }];

test('only connected live answer routes can ask on a schedule', () => {
  const prompt = field('prompt', { required: true });
  const providers = [
    provider({ id: 'live', operations: answers([prompt]) }),
    provider({ id: 'import', operations: answers([prompt], ['answer']) }),
    provider({ id: 'off', enabled: false }),
    provider({ id: 'unset', configured: false }),
    provider({ id: 'rank', capabilities: ['rank'] }),
  ];
  expect(liveAnswerRoutes(providers).map(({ id }) => id)).toEqual(['live']);
});

test('a route asks only for its own fields', () => {
  const fields = ['prompt', 'engine', 'brand', 'comparisonDomains', 'model'].map((name) => field(name));
  expect(routeFields(provider({ operations: answers(fields) })).map(({ name }) => name)).toEqual(['engine', 'model']);
  expect(routeFields(provider({}))).toEqual([]);
});

test('an empty field is not sent, and a number is sent as one', () => {
  const fields = [field('engine'), field('model'), field('results', { type: 'number' })];
  expect(optionsOf(fields, { engine: ' Search answers ', model: '  ', results: '20', prompt: 'mine' })).toEqual({
    engine: 'Search answers',
    results: 20,
  });
});

test('names a route with its options and timing', () => {
  const route: BuyerQuestionRoute = {
    watchId: 'w',
    providerId: 'live',
    engine: 'Search answers',
    model: '',
    scheduleId: 's',
    intervalMinutes: 20160,
    enabled: true,
    nextRunAt: null,
  };
  expect(routeLine(route, 'Live answers')).toBe('Live answers · Search answers, every 2 weeks');
  expect(routeLine({ ...route, enabled: false }, 'Live answers')).toBe('Live answers · Search answers, paused');
  expect(routeLine({ ...route, engine: null, scheduleId: null, intervalMinutes: null, enabled: null }, 'Live')).toBe(
    'Live, saved, not scheduled',
  );
  expect(intervalWords(4320)).toBe('every 3 days');
  expect(intervalWords(90)).toBe('every 90 minutes');
});

test('a schedule is offered at four intervals, first every 2 weeks', () => {
  expect(trackingIntervals.map(intervalName)).toEqual(['Every day', 'Every week', 'Every 2 weeks', 'Every 30 days']);
  expect(intervalName(usualInterval)).toBe('Every 2 weeks');
  expect(intervalOf('10080')).toBe(10080);
  expect(intervalOf('7')).toBe(usualInterval);
});

test('the tracking preview says what gets scheduled and how often it runs', () => {
  expect(previewLine(preview)).toBe('2 new schedules, about 4 runs every 30 days.');
  expect(previewLine({ ...preview, toTrack: 1, alreadyTracked: 1, runsPer30Days: 1 })).toBe(
    '1 new schedule, about 1 run every 30 days. 1 question is already asked on this route.',
  );
  expect(previewLine({ ...preview, toTrack: 0, alreadyTracked: 2 })).toBe(
    'Every saved question is already asked on this route. Nothing new to schedule.',
  );
});

test('the tracking preview says which schedules take the current product name and competitors', () => {
  const update = { toTrack: 0, toUpdate: 2, alreadyTracked: 2, runsPer30Days: 0 };
  expect(previewLine(update)).toBe(
    'Every saved question is already asked on this route. 2 of them get the current product name and competitors.',
  );
  expect(confirmLabel(update)).toBe('Update 2 questions');
  const mixed = { ...update, toTrack: 1, toUpdate: 1, runsPer30Days: 2.1 };
  expect(previewLine(mixed)).toBe(
    '1 new schedule, about 2 runs every 30 days. 2 questions are already asked on this route. 1 of them gets the current product name and competitors.',
  );
  expect(confirmLabel(mixed)).toBe('Schedule 1 question');
  const where = 'They also show under Schedules and the Watchlist, where you can pause them.';
  const updated = 'Updated 1 question with the current product name and competitors.';
  expect(trackedLine({ tracked: done, updated: done })).toBe(`Scheduled 1 question. ${updated} ${where}`);
  expect(trackedLine({ tracked: [], updated: done })).toBe(`${updated} ${where}`);
});

test('the tracking preview counts whole runs, at least one for a rare schedule', () => {
  const rare = { ...preview, toTrack: 1 };
  expect(previewLine({ ...rare, runsPer30Days: 0.1 })).toBe('1 new schedule, about 1 run every 30 days.');
  expect(previewLine({ ...rare, runsPer30Days: 0.6 })).toBe('1 new schedule, about 1 run every 30 days.');
  expect(previewLine({ ...rare, toTrack: 3, runsPer30Days: 6.4 })).toBe('3 new schedules, about 6 runs every 30 days.');
  expect(previewLine({ ...rare, toTrack: 2, runsPer30Days: 4.3 })).toBe('2 new schedules, about 4 runs every 30 days.');
});

test('a preview can be confirmed while something is left to do and nothing was done', () => {
  const planned = { ...preview, tracked: [], updated: [] };
  expect(canConfirm(planned)).toBe(true);
  expect(canConfirm({ ...planned, toTrack: 0 })).toBe(false);
  expect(canConfirm({ ...planned, tracked: done })).toBe(false);
  expect(isApplied({ tracked: [], updated: done })).toBe(true);
});

test('the cost of one run stands beside what comparable runs cost', () => {
  const cost = { currency: 'USD', minimum: 0.012, maximum: 0.02, mean: 0.015, samples: 6 };
  expect(costLine({ meteredRuns: 1, plannedCalls: 1, cost })).toBe(
    'One run reserves 1 supplier call. Previously reported cost: 0.012–0.02 USD, from 6 comparable runs.',
  );
  expect(costLine({ meteredRuns: 1, plannedCalls: 3, cost: null })).toBe(
    'One run reserves 3 supplier calls. No comparable cost data is available.',
  );
  expect(costLine({ meteredRuns: 1, plannedCalls: null, cost: null })).toBe(
    '1 metered run per check. No comparable cost data is available.',
  );
});
