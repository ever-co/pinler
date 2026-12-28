import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  confirmLabel, intervalLabel, linesOf, liveAnswerRoutes, missesProduct, pageRange, pausedLine, previewLine, readingLines,
  removalLine, routeFields, routeLine, scheduledRemovals, trackedLine,
} from '../src/lib/mentions.ts';

const field = (name, required = false) => ({ name, label: name, type: 'text', required });
const answers = (fields, sampleFields) => ({ answers: { description: '', fields, sampleFields } });
const reading = (change) => ({ state: 'found', linksProduct: false, mentionsProduct: false, competitorsLinked: [],
  competitorsMentioned: [], checkedAt: '2026-12-08T10:00:00.000Z', ...change });

test('reads one item per line without blank lines', () => {
  assert.deepEqual(linesOf(' Which app is best? \r\n\n  \nHow do I cut no-shows?'),
    ['Which app is best?', 'How do I cut no-shows?']);
  assert.deepEqual(linesOf(''), []);
});

test('only connected live answer routes can ask on a schedule', () => {
  const providers = [
    { id: 'live', name: 'Live', configured: true, capabilities: ['answers'], operations: answers([field('prompt', true)]) },
    { id: 'import', name: 'Import', configured: true, capabilities: ['answers'],
      operations: answers([field('prompt', true)], ['answer']) },
    { id: 'off', name: 'Off', enabled: false, configured: true, capabilities: ['answers'] },
    { id: 'unset', name: 'Unset', configured: false, capabilities: ['answers'] },
    { id: 'rank', name: 'Rank', configured: true, capabilities: ['rank'] },
  ];
  assert.deepEqual(liveAnswerRoutes(providers).map(provider => provider.id), ['live']);
});

test('a route asks only for its own fields', () => {
  const provider = { id: 'live', name: 'Live', configured: true, capabilities: ['answers'],
    operations: answers([field('prompt', true), field('engine'), field('brand'), field('comparisonDomains'), field('model')]) };
  assert.deepEqual(routeFields(provider).map(item => item.name), ['engine', 'model']);
  assert.deepEqual(routeFields({ ...provider, operations: undefined }), []);
});

test('names a route with its options and timing', () => {
  const route = { watchId: 'w', providerId: 'live', engine: 'Search answers', model: '', scheduleId: 's',
    intervalMinutes: 20160, enabled: true, nextRunAt: null };
  assert.equal(routeLine(route, 'Live answers'), 'Live answers · Search answers, every 2 weeks');
  assert.equal(routeLine({ ...route, enabled: false }, 'Live answers'), 'Live answers · Search answers, paused');
  assert.equal(routeLine({ ...route, engine: null, scheduleId: null, intervalMinutes: null, enabled: null }, 'Live'),
    'Live, saved, not scheduled');
  assert.equal(intervalLabel(4320), 'every 3 days');
  assert.equal(intervalLabel(90), 'every 90 minutes');
});

test('the tracking preview says what gets scheduled and how often it runs', () => {
  const preview = { toTrack: 2, alreadyTracked: 0, runsPer30Days: 4 };
  assert.equal(previewLine(preview), '2 new schedules, about 4 runs every 30 days.');
  assert.equal(previewLine({ ...preview, toTrack: 1, alreadyTracked: 1, runsPer30Days: 1 }),
    '1 new schedule, about 1 run every 30 days. 1 question is already asked on this route.');
  assert.equal(previewLine({ ...preview, toTrack: 0, alreadyTracked: 2 }),
    'Every saved question is already asked on this route. Nothing new to schedule.');
});

test('the tracking preview says which schedules take the current product name and competitors', () => {
  const preview = { toTrack: 0, toUpdate: 2, alreadyTracked: 2, runsPer30Days: 0, tracked: [], updated: [] };
  assert.equal(previewLine(preview),
    'Every saved question is already asked on this route. 2 of them get the current product name and competitors.');
  assert.equal(confirmLabel(preview), 'Update 2 questions');
  const mixed = { ...preview, toTrack: 1, toUpdate: 1, runsPer30Days: 2.1 };
  assert.equal(previewLine(mixed), '1 new schedule, about 2 runs every 30 days. 2 questions are already asked on this '
    + 'route. 1 of them gets the current product name and competitors.');
  assert.equal(confirmLabel(mixed), 'Schedule 1 question');
  const tracked = [{ question: 'Which salon booking app is best?', watchId: 'w', scheduleId: 's' }];
  assert.equal(trackedLine({ ...mixed, tracked, updated: tracked }), 'Scheduled 1 question. Updated 1 question with the '
    + 'current product name and competitors. They also show under Schedules and the Watchlist, where you can pause them.');
  assert.equal(trackedLine({ ...mixed, tracked: [], updated: tracked }), 'Updated 1 question with the current product '
    + 'name and competitors. They also show under Schedules and the Watchlist, where you can pause them.');
});

test('the tracking preview counts whole runs, at least one for a rare schedule', () => {
  const preview = { toTrack: 1, alreadyTracked: 0 };
  assert.equal(previewLine({ ...preview, runsPer30Days: 0.1 }), '1 new schedule, about 1 run every 30 days.');
  assert.equal(previewLine({ ...preview, runsPer30Days: 0.6 }), '1 new schedule, about 1 run every 30 days.');
  assert.equal(previewLine({ ...preview, toTrack: 3, runsPer30Days: 6.4 }), '3 new schedules, about 6 runs every 30 days.');
  assert.equal(previewLine({ ...preview, toTrack: 2, runsPer30Days: 4.3 }), '2 new schedules, about 4 runs every 30 days.');
});

test('a page reading says what it found about the product and its competitors', () => {
  const url = 'https://blog.example.org/best-booking';
  assert.deepEqual(readingLines(reading({ linksProduct: true, mentionsProduct: true, competitorsLinked: ['rival.example'],
    competitorsMentioned: ['rival.example', 'bookfast.example'] }), url),
  ['Links to your product.', 'Links rival.example.', 'Names bookfast.example.']);
  assert.deepEqual(readingLines(reading({ mentionsProduct: true }), url), ['Names your product without a link.']);
  assert.deepEqual(readingLines(reading({}), url), ['Does not name or link your product.']);
  assert.match(readingLines(reading({ state: 'gone' }), url)[0], /^The page is gone/);
  assert.match(readingLines(reading({ state: 'unreadable' }), url)[0], /^The page could not be read/);
});

test('an http page reads as unreadable because Pinler reads only https pages', () => {
  const unreadable = reading({ state: 'unreadable' });
  assert.deepEqual(readingLines(unreadable, 'http://blog.example.org/best-booking'),
    ['Pinler reads only https pages, and this one is http. Open it to read it yourself.']);
  assert.deepEqual(readingLines(unreadable, 'HTTP://blog.example.org/'),
    ['Pinler reads only https pages, and this one is http. Open it to read it yourself.']);
  assert.match(readingLines(reading({ state: 'gone' }), 'http://blog.example.org/')[0], /^The page is gone/);
});

test('removing a question asked on a schedule says saving pauses it', () => {
  const route = (enabled) => ({ watchId: 'w', providerId: 'live', engine: null, model: null, scheduleId: 's',
    intervalMinutes: 20160, enabled, nextRunAt: null });
  const saved = { revision: 3, competitors: [], updatedAt: null, questions: [
    { question: 'Which salon booking app is best?', routes: [route(true)] },
    { question: 'How do I cut salon no-shows?', routes: [route(false), route(true)] },
    { question: 'Which salon app sends reminders?', routes: [route(false)] },
    { question: 'What does salon software cost?', routes: [] },
  ] };
  assert.equal(scheduledRemovals(saved, ['  Which salon   booking app is best? ']), 1);
  assert.equal(scheduledRemovals(saved, []), 2);
  assert.equal(scheduledRemovals(saved, saved.questions.map(item => item.question)), 0);
  assert.equal(removalLine(1), 'You removed a question that is asked on a schedule. Saving pauses its schedules.');
  assert.equal(removalLine(2), 'You removed 2 questions that are asked on a schedule. Saving pauses their schedules.');
  assert.equal(pausedLine(1), 'Paused 1 schedule of the questions you removed.');
  assert.equal(pausedLine(3), 'Paused 3 schedules of the questions you removed.');
});

test('a page misses the product when it names competitors and leaves the product out', () => {
  assert.equal(missesProduct(reading({ competitorsMentioned: ['rival.example'] })), true);
  assert.equal(missesProduct(reading({ competitorsLinked: ['rival.example'], mentionsProduct: true })), false);
  assert.equal(missesProduct(reading({})), false);
  assert.equal(missesProduct(reading({ state: 'gone', competitorsLinked: ['rival.example'] })), false);
  assert.equal(missesProduct(null), false);
});

test('a page range counts from one', () => {
  assert.equal(pageRange({ offset: 20, total: 45 }, 20), '21–40 of 45');
  assert.equal(pageRange({ offset: 0, total: 0 }, 0), '');
});
