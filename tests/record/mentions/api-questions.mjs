// SPDX-License-Identifier: Apache-2.0
// T1305, T1373 and T1371 for operations 1 to 4: what the old API answers to reading and saving buyer questions, to
// suggestions and to tracking, on made-up projects. The requests of the old route test come first, named after it; the
// edges follow. Nothing here reaches an outside service: the answer route is configured with a made-up key and no
// schedule ever comes due.
import { apiFile, unknownProject } from './api-steps.mjs';

const file = 'api-buyer-questions';
const from = ['apps/api/src/buyer-questions.controller.ts', 'apps/api/src/buyer-questions.service.ts', 'apps/api/src/dto.ts'];
const oldTest = 'apps/api/test/buyer-questions-routes.test.mjs';
const best = 'Which salon booking app is best?';
const noShows = 'How do I cut salon no-shows?';
const reminders = 'Which salon app sends reminders?';
const project = { name: 'Chairbook', domain: 'chairbook.example.com' };
const profile = { name: 'Chairbook', kind: 'saas', summary: 'Salon booking.', description: 'Online booking for salons.',
  pricing: 'paid', openSource: false, categories: ['Salon booking', 'Chairbook apps'] };
const moments = { start: '2026-01-05T09:00:00.000Z', save: '2026-01-06T09:00:00.000Z', track: '2026-01-07T09:00:00.000Z',
  edit: '2026-01-08T09:00:00.000Z', later: '2026-01-09T09:00:00.000Z' };

const keywordRun = (projectId, observations) => ({ table: 'research_runs', projectId, providerId: 'keyword-ideas',
  capability: 'keywords', input: { seed: 'salon booking' }, series: 'made-up', status: 'completed', observations });
const keyword = (label, volume, difficulty) => ({ kind: 'keyword', label, value: volume, details: { difficulty, intent: 'commercial' } });

async function insertRun(bench, run) {
  const { rows } = await bench.raw.query('insert into research_runs (project_id, provider_id, capability, input, series, status, '
    + 'observations, completed_at) values ($1, $2, $3, $4::jsonb, $5, $6, $7::jsonb, now()) returning id',
  [run.projectId, run.providerId, run.capability, JSON.stringify(run.input), run.series, run.status, JSON.stringify(run.observations)]);
  return { id: rows[0].id };
}

async function projects(api) {
  await api.at(moments.start);
  const created = async (name, body, as = 'alpha') => (await api.ask({ name, method: 'POST', path: '/v1/projects', body, as,
    setup: 'a project', expect: 201 })).body.id;
  return {
    main: await created('the project of the old test', project),
    french: await created('a project in French', { name: 'Chaisier', domain: 'chaisier.example.fr', market: 'FR', language: 'fr' }),
    quiet: await created('a project with nothing to go on', { name: 'Quiet', domain: 'quiet.example.com' }),
    other: await created('a project of another workspace', { name: 'Otherbook', domain: 'otherbook.example.com' }, 'beta'),
  };
}

async function readAndSave(api, ids) {
  const base = '/v1/projects/' + ids.main;
  const put = (name, body, extra = {}) => api.ask({ name, method: 'PUT', path: base + '/buyer-questions', body, ...extra });
  await api.ask({ name: 'nothing saved yet', path: base + '/buyer-questions', test: oldTest + ':68-69', empty: true });
  await api.at(moments.save);
  await put('doubles and competitors written as addresses', { revision: 0,
    questions: [' Which salon booking app is best? ', 'which salon booking app is best', noShows],
    competitors: ['https://www.Rival.example/pricing', 'rival.example', 'bookfast.example'] }, { test: oldTest + ':70-77', expect: 200 });
  await put('a stale revision', { revision: 0, questions: [], competitors: [] }, { test: oldTest + ':78-79' });
  await put('the same list again', { revision: 1, questions: [best, noShows], competitors: ['rival.example', 'bookfast.example'] },
    { test: oldTest + ':80-82' });
  await put('a competitor that is no site', { revision: 1, questions: [], competitors: ['not a site'] }, { test: oldTest + ':83-84' });
  await put('a question of 301 characters', { revision: 1, questions: ['x'.repeat(301)], competitors: [] }, { test: oldTest + ':85-86' });
  await api.ask({ name: 'another workspace', path: base + '/buyer-questions', as: 'beta', test: oldTest + ':87' });
  await api.ask({ name: 'no key', path: base + '/buyer-questions', as: null });
  await api.ask({ name: 'an unknown project', path: '/v1/projects/' + unknownProject + '/buyer-questions' });
  await api.ask({ name: 'a project id that is no id', path: '/v1/projects/not-an-id/buyer-questions' });
  await put('a body with an unknown member on another workspace', { revision: 1, questions: [], competitors: [], extra: true },
    { as: 'beta', note: 'two refusals at once: the body is checked before the project' });
  await put('a stale revision with a competitor that is no site', { revision: 0, questions: [], competitors: ['not a site'] },
    { note: 'two refusals at once' });
  await put('a revision written as 1.0', null, { bodyText: '{"revision":1.0,"questions":["' + best + '"],"competitors":[]}', expect: 200 });
  await put('300 wide characters and ten competitors', { revision: 2,
    questions: ['😀'.repeat(300), 'Какое приложение для салона лучше?', '美容院の予約アプリはどれ？', 'Q 2026?', 'Q 2027?'],
    competitors: Array.from({ length: 10 }, (_, index) => 'rival' + index + '.example') }, { expect: 200 });
  await put('301 wide characters', { revision: 3, questions: ['😀'.repeat(301)], competitors: [] });
  await put('eleven competitors', { revision: 3, questions: [], competitors: Array.from({ length: 11 }, (_, i) => 'r' + i + '.example') });
  await put('fifty questions', { revision: 3, questions: Array.from({ length: 50 }, (_, index) => 'Question ' + index + '?'), competitors: [] }, { expect: 200 });
  await put('fifty-one questions', { revision: 4, questions: Array.from({ length: 51 }, (_, i) => 'Question ' + i + '?'), competitors: [] });
  await put('back to the two questions', { revision: 4, questions: [best, noShows], competitors: ['rival.example'] }, { expect: 200 });
  await api.ask({ name: 'the saved list', path: base + '/buyer-questions' });
}

async function suggestions(api, ids, bench) {
  const suggest = (name, id, body, extra = {}) => api.ask({ name, method: 'POST', path: '/v1/projects/' + id
    + '/buyer-questions/suggestions', body, ...extra });
  await suggest('nothing to go on', ids.quiet, {}, { test: oldTest + ':92-93' });
  await api.ask({ name: 'the profile of the old test', method: 'PUT', path: '/v1/projects/' + ids.main + '/profile', body: profile,
    setup: 'a product profile', expect: 200 });
  await suggest('from the profile and the competitors', ids.main, { limit: 10 }, { test: oldTest + ':94-103' });
  await api.ask({ name: 'suggestions save nothing', path: '/v1/projects/' + ids.main + '/buyer-questions', test: oldTest + ':104' });
  await api.step('keyword research of the project', 'a completed keyword run', () => insertRun(api.bench, keywordRun(ids.main, [
    keyword('salon booking software', 1300, 40), keyword('how to reduce salon no-shows', 480, 10), keyword('chairbook pricing', 90, 5),
    keyword('best barber POS', 210, 30), keyword('  salon   booking software ', 900, 20), keyword('top 10 nail apps', 140, 25)])));
  await suggest('from keywords, the profile and the competitors', ids.main, {});
  await suggest('one suggestion', ids.main, { limit: 1 });
  await suggest('fifty suggestions at most', ids.main, { limit: 50 });
  await suggest('no suggestion asked', ids.main, { limit: 0 });
  await suggest('fifty-one asked', ids.main, { limit: 51 });
  await suggest('a limit written as 5e0', ids.main, null, { bodyText: '{"limit":5e0}' });
  await suggest('a limit in quotes', ids.main, { limit: '5' });
  await suggest('an unknown member', ids.main, { limit: 5, prompt: 'x' });
  await api.step('keyword research in French', 'a completed keyword run', () => insertRun(api.bench, keywordRun(ids.french, [
    keyword('logiciel de réservation salon', 300, 20), keyword('comment réduire les absences', 120, 10)])));
  await api.ask({ name: 'competitors of the French project', method: 'PUT', path: '/v1/projects/' + ids.french + '/buyer-questions',
    body: { revision: 0, questions: [], competitors: ['rival.example'] }, setup: 'saved competitors', expect: 200 });
  await suggest('a project in French keeps the query as typed', ids.french, {});
  await suggest('another workspace', ids.main, {}, { as: 'beta' });
}

async function tracking(api, ids, bench) {
  const base = '/v1/projects/' + ids.main;
  const track = (name, body, extra = {}) => api.ask({ name, method: 'POST', path: base + '/buyer-questions/track', body, ...extra });
  const live = { providerId: 'brave-answers', intervalMinutes: 20160 };
  await api.at(moments.track);
  await api.ask({ name: 'no questions to track', method: 'POST', path: '/v1/projects/' + ids.quiet + '/buyer-questions/track',
    body: live, test: oldTest + ':109-110' });
  await track('an answer route without its key', live, { test: oldTest + ':113-114' });
  await api.ask({ name: 'a made-up key for the answer route', method: 'PATCH', path: '/v1/providers/brave-answers/settings',
    body: { credentials: { apiKey: 'made-up-answer-route-key' } }, setup: 'a configured answer route', expect: 200 });
  await track('a prompt given in the options', { ...live, options: { prompt: 'Other' } }, { test: oldTest + ':117-119' });
  await track('the brand and competitors given in the options', { ...live, options: { brand: 'X', comparisonDomains: 'y.example' } });
  await track('an import route', { providerId: 'answer-evidence', intervalMinutes: 20160, options: { engine: 'Recorded engine' } },
    { test: oldTest + ':120-122' });
  await track('a provider without answers', { providerId: 'page-audit', intervalMinutes: 20160 });
  await track('the preview', live, { test: oldTest + ':124-131' });
  await track('a confirm without the revision', { ...live, confirm: true }, { test: oldTest + ':132-134' });
  await track('a confirm of an older revision', { ...live, confirm: true, revision: 0 }, { test: oldTest + ':135-139' });
  await track('a confirm without the revision on another workspace', { ...live, confirm: true }, { as: 'beta',
    note: 'two refusals at once: the missing revision is told before the project' });
  await track('fourteen minutes', { ...live, intervalMinutes: 14 });
  await track('fifteen minutes', { ...live, intervalMinutes: 15 });
  await track('once a year', { ...live, intervalMinutes: 525600 }, { test: oldTest + ':157-166' });
  await track('more than a year', { ...live, intervalMinutes: 525601 });
  await track('a provider id with an accented letter', { ...live, providerId: 'réponses' });
  const { revision } = (await track('the preview before confirming', live, { expect: 200 })).body;
  await track('the confirm', { ...live, confirm: true, revision }, { test: oldTest + ':141-150', expect: 200 });
  await api.ask({ name: 'the questions with their routes', path: base + '/buyer-questions', test: oldTest + ':148-150' });
  await track('the confirm again', { ...live, confirm: true, revision }, { test: oldTest + ':151-154' });
  await api.at(moments.edit);
  await api.ask({ name: 'a second competitor', method: 'PUT', path: base + '/buyer-questions', test: oldTest + ':178-179',
    body: { revision, questions: [best, noShows], competitors: ['rival.example', 'bookfast.example'] }, expect: 200 });
  await track('the preview after the edit', live, { test: oldTest + ':181-183' });
  await track('the confirm after the edit', { ...live, confirm: true, revision: revision + 1 }, { test: oldTest + ':184-193' });
  await api.ask({ name: 'a watch without a schedule', method: 'POST', path: base + '/watchlist', setup: 'a watch',
    body: { providerId: 'brave-answers', capability: 'answers', kind: 'prompt', name: reminders, input: { prompt: reminders, brand: 'Chairbook' } },
    expect: 201 });
  await api.ask({ name: 'a third question', method: 'PUT', path: base + '/buyer-questions',
    body: { revision: revision + 1, questions: [best, noShows, reminders], competitors: ['rival.example', 'bookfast.example'] },
    expect: 200 });
  await track('the confirm schedules the watch', { ...live, confirm: true, revision: revision + 2 }, { test: oldTest + ':195-208',
    expect: 200 });
  await track('a second route with another model', { ...live, intervalMinutes: 1440, confirm: true, revision: revision + 2,
    options: { model: 'model-1440' } }, { test: oldTest + ':220-223', expect: 200 });
  await api.at(moments.later);
  await api.ask({ name: 'one question kept', method: 'PUT', path: base + '/buyer-questions', test: oldTest + ':228-230',
    body: { revision: revision + 2, questions: [best], competitors: ['rival.example', 'bookfast.example'] }, expect: 200 });
  await api.ask({ name: 'a question back', method: 'PUT', path: base + '/buyer-questions', test: oldTest + ':234-236',
    body: { revision: revision + 3, questions: [best, noShows], competitors: ['rival.example', 'bookfast.example'] }, expect: 200 });
  await api.ask({ name: 'the answer route turned off', method: 'PATCH', path: '/v1/providers/brave-answers/settings',
    body: { enabled: false }, setup: 'a disabled answer route', expect: 200 });
  await track('a disabled answer route', live);
  await api.ask({ name: 'the answer route turned on', method: 'PATCH', path: '/v1/providers/brave-answers/settings',
    body: { enabled: true }, setup: 'the answer route again', expect: 200 });
  await racedConfirms(api, ids, bench);
}

// Two confirms at once, through the old service as the old test does. Which of the two schedules is left to the
// database, so the file keeps what does not depend on it.
async function racedConfirms(api, ids, bench) {
  const base = '/v1/projects/' + ids.french;
  await api.ask({ name: 'two questions of the French project', method: 'PUT', path: base + '/buyer-questions',
    body: { revision: 1, questions: ['Quelle application de réservation ?', 'Comment réduire les absences ?'], competitors: [] },
    setup: 'saved questions', expect: 200 });
  const service = await bench.service('apps/api/dist/buyer-questions.service.js', 'BuyerQuestionsService');
  const confirm = { providerId: 'brave-answers', intervalMinutes: 20160, confirm: true, revision: 2 };
  await api.step('two confirms at once', 'two confirms sent together', async () => {
    const both = await bench.during(() => Promise.all([service.track('alpha', ids.french, confirm),
      service.track('alpha', ids.french, confirm)]));
    return { tracked: both.map((item) => item.tracked.length).toSorted(), alreadyTracked: both.map((item) => item.alreadyTracked).toSorted() };
  });
  await api.ask({ name: 'each question has one route after the two confirms', path: base + '/buyer-questions',
    test: oldTest + ':239-252' });
}

export async function questionRoutes(bench, book) {
  const api = apiFile(bench, book, file, from);
  api.bench = bench;
  const ids = await projects(api);
  await readAndSave(api, ids);
  await suggestions(api, ids, bench);
  await tracking(api, ids, bench);
  return ids;
}
