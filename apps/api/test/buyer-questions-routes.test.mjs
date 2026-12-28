import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { setTimeout as sleep } from 'node:timers/promises';
import { createApp } from '../dist/app.js';
import { BuyerQuestionsService } from '../dist/buyer-questions.service.js';

const review = '<html><body><h1>Best salon booking apps</h1><p>We compared <a href="https://slotwise.example.com/">Slotwise</a>'
  + ' with <a href="https://rival.example/pricing">Rival</a>.</p></body></html>';

async function pages(t) {
  const server = createServer((request, response) => {
    if (request.url === '/best-booking') {
      response.writeHead(200, { 'content-type': 'text/html' });
      response.end(review);
      return;
    }
    response.writeHead(404);
    response.end();
  });
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  t.after(() => server.close());
  return 'http://127.0.0.1:' + server.address().port;
}

async function start(t) {
  const alpha = randomBytes(32).toString('base64url');
  const beta = randomBytes(32).toString('base64url');
  process.env.PINLER_LISTING_FETCH_ORIGIN = await pages(t);
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_CREDENTIALS_SECRET = randomBytes(32).toString('base64url');
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(async () => {
    await app.close();
    delete process.env.PINLER_LISTING_FETCH_ORIGIN;
  });
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, payload, key = alpha) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + key, 'content-type': 'application/json' },
      body: payload === undefined ? undefined : JSON.stringify(payload) });
    const text = await response.text();
    return { status: response.status, body: text ? JSON.parse(text) : undefined };
  }
  const project = (await request('POST', '/projects', { name: 'Slotwise', domain: 'slotwise.example.com' })).body;
  return { request, project: '/projects/' + project.id, projectId: project.id, beta, app };
}

async function capture(request, project, input) {
  const job = await request('POST', project + '/runs', { providerId: 'answer-evidence', capability: 'answers', input });
  assert.equal(job.status, 202, JSON.stringify(job.body));
  for (let attempt = 0; attempt < 100; attempt += 1) {
    const run = (await request('GET', project + '/runs/' + job.body.id)).body;
    if (run.status === 'completed') return run;
    assert.notEqual(run.status, 'failed', JSON.stringify(run));
    await sleep(100);
  }
  assert.fail('The capture did not complete.');
}

test('buyer questions are saved whole with a revision, and competitors as their sites', { timeout: 60000 }, async t => {
  const { request, project, beta } = await start(t);
  assert.deepEqual((await request('GET', project + '/buyer-questions')).body,
    { revision: 0, competitors: [], questions: [], updatedAt: null });
  const saved = await request('PUT', project + '/buyer-questions', { revision: 0,
    questions: [' Which salon booking app is best? ', 'which salon booking app is best', 'How do I cut salon no-shows?'],
    competitors: ['https://www.Rival.example/pricing', 'rival.example', 'bookfast.example'] });
  assert.equal(saved.status, 200, JSON.stringify(saved.body));
  assert.equal(saved.body.revision, 1);
  assert.deepEqual(saved.body.competitors, ['rival.example', 'bookfast.example']);
  assert.deepEqual(saved.body.questions, [{ question: 'Which salon booking app is best?', routes: [] },
    { question: 'How do I cut salon no-shows?', routes: [] }]);
  const stale = await request('PUT', project + '/buyer-questions', { revision: 0, questions: [], competitors: [] });
  assert.equal(stale.status, 409);
  const unchanged = await request('PUT', project + '/buyer-questions', { revision: 1,
    questions: ['Which salon booking app is best?', 'How do I cut salon no-shows?'], competitors: ['rival.example', 'bookfast.example'] });
  assert.equal(unchanged.body.revision, 1);
  const unreadable = await request('PUT', project + '/buyer-questions', { revision: 1, questions: [], competitors: ['not a site'] });
  assert.deepEqual([unreadable.status, unreadable.body.message], [400, 'Give each competitor as its site, such as acme.com.']);
  const long = await request('PUT', project + '/buyer-questions', { revision: 1, questions: ['x'.repeat(301)], competitors: [] });
  assert.equal(long.status, 400);
  assert.equal((await request('GET', project + '/buyer-questions', undefined, beta)).status, 404);
});

test('suggestions come from the profile and competitors, never naming the product', { timeout: 60000 }, async t => {
  const { request, project } = await start(t);
  const empty = await request('POST', project + '/buyer-questions/suggestions', {});
  assert.equal(empty.status, 409);
  await request('PUT', project + '/profile', { name: 'Slotwise', kind: 'saas', summary: 'Salon booking.',
    description: 'Online booking for salons.', pricing: 'paid', openSource: false, categories: ['Salon booking', 'Slotwise apps'] });
  await request('PUT', project + '/buyer-questions', { revision: 0, questions: [], competitors: ['rival.example'] });
  const suggested = await request('POST', project + '/buyer-questions/suggestions', { limit: 10 });
  assert.equal(suggested.status, 200, JSON.stringify(suggested.body));
  assert.deepEqual(suggested.body.suggestions.map(item => item.question), [
    'What is the best salon booking software?',
    'What are the best alternatives to rival.example?',
  ]);
  assert.deepEqual(suggested.body.sources, { keywordRuns: 0, categories: 2, competitors: 1 });
  assert.deepEqual((await request('GET', project + '/buyer-questions')).body.questions, []);
});

test('tracking previews the cost, then schedules each question once on a live route', { timeout: 60000 }, async t => {
  const { request, project } = await start(t);
  const none = await request('POST', project + '/buyer-questions/track', { providerId: 'brave-answers', intervalMinutes: 20160 });
  assert.equal(none.status, 409);
  await request('PUT', project + '/buyer-questions', { revision: 0,
    questions: ['Which salon booking app is best?', 'How do I cut salon no-shows?'], competitors: ['rival.example'] });
  const unconnected = await request('POST', project + '/buyer-questions/track', { providerId: 'brave-answers', intervalMinutes: 20160 });
  assert.equal(unconnected.status, 503);
  const configured = await request('PATCH', '/providers/brave-answers/settings', { credentials: { apiKey: 'test-key' } });
  assert.equal(configured.status, 200, JSON.stringify(configured.body));
  const filled = await request('POST', project + '/buyer-questions/track', { providerId: 'brave-answers', intervalMinutes: 20160,
    options: { prompt: 'Other' } });
  assert.deepEqual([filled.status, filled.body.message], [400, 'Leave out prompt: Pinler fills them from the saved questions.']);
  const imported = await request('POST', project + '/buyer-questions/track', { providerId: 'answer-evidence',
    intervalMinutes: 20160, options: { engine: 'Recorded engine' } });
  assert.equal(imported.status, 400);

  const preview = await request('POST', project + '/buyer-questions/track', { providerId: 'brave-answers', intervalMinutes: 20160 });
  assert.equal(preview.status, 200, JSON.stringify(preview.body));
  assert.deepEqual([preview.body.toTrack, preview.body.alreadyTracked, preview.body.runsPer30Days, preview.body.tracked],
    [2, 0, 4.3, []]);
  assert.equal(preview.body.estimate.meteredRuns, 1);
  assert.equal(preview.body.revision, 1);
  assert.deepEqual((await request('GET', project + '/schedules')).body, []);
  assert.deepEqual((await request('GET', project + '/estimates')).body.map(item => item.providerId), ['brave-answers']);
  const unpinned = await request('POST', project + '/buyer-questions/track', { providerId: 'brave-answers',
    intervalMinutes: 20160, confirm: true });
  assert.deepEqual([unpinned.status, unpinned.body.message], [400, 'Give the revision from the preview to confirm.']);
  const stale = await request('POST', project + '/buyer-questions/track', { providerId: 'brave-answers',
    intervalMinutes: 20160, confirm: true, revision: 0 });
  assert.deepEqual([stale.status, stale.body.message],
    [409, 'The buyer questions changed since the preview. Preview again, then schedule.']);
  assert.deepEqual((await request('GET', project + '/schedules')).body, []);

  const confirmed = await request('POST', project + '/buyer-questions/track', { providerId: 'brave-answers',
    intervalMinutes: 20160, confirm: true, revision: preview.body.revision });
  assert.deepEqual(confirmed.body.tracked.map(item => item.question),
    ['Which salon booking app is best?', 'How do I cut salon no-shows?']);
  const watched = (await request('GET', project + '/watchlist')).body;
  assert.deepEqual(watched.map(item => [item.kind, item.input.brand, item.input.comparisonDomains]).sort(),
    [['prompt', 'Slotwise', 'rival.example'], ['prompt', 'Slotwise', 'rival.example']]);
  const read = (await request('GET', project + '/buyer-questions')).body;
  const route = read.questions[0].routes[0];
  assert.deepEqual([route.providerId, route.intervalMinutes, route.enabled], ['brave-answers', 20160, true]);
  const again = await request('POST', project + '/buyer-questions/track', { providerId: 'brave-answers',
    intervalMinutes: 20160, confirm: true, revision: 1 });
  assert.deepEqual([again.body.toTrack, again.body.alreadyTracked, again.body.tracked], [0, 2, []]);
  assert.equal((await request('GET', project + '/schedules')).body.length, 2);
});

test('a question asked once a year still counts toward the runs', { timeout: 60000 }, async t => {
  const { request, project } = await start(t);
  await request('PATCH', '/providers/brave-answers/settings', { credentials: { apiKey: 'test-key' } });
  await request('PUT', project + '/buyer-questions', { revision: 0, questions: ['Which salon booking app is best?'],
    competitors: [] });
  const yearly = await request('POST', project + '/buyer-questions/track', { providerId: 'brave-answers',
    intervalMinutes: 525600 });
  assert.equal(yearly.status, 200, JSON.stringify(yearly.body));
  assert.deepEqual([yearly.body.toTrack, yearly.body.runsPer30Days], [1, 0.1]);
});

test('tracking again after an edit updates the schedules in place', { timeout: 60000 }, async t => {
  const { request, project } = await start(t);
  const best = 'Which salon booking app is best?';
  const noShows = 'How do I cut salon no-shows?';
  const track = body => request('POST', project + '/buyer-questions/track', { providerId: 'brave-answers',
    intervalMinutes: 20160, ...body });
  await request('PATCH', '/providers/brave-answers/settings', { credentials: { apiKey: 'test-key' } });
  await request('PUT', project + '/buyer-questions', { revision: 0, questions: [best, noShows], competitors: ['rival.example'] });
  await track({ confirm: true, revision: 1 });
  const before = (await request('GET', project + '/schedules')).body;
  await request('PUT', project + '/buyer-questions', { revision: 1, questions: [best, noShows],
    competitors: ['rival.example', 'bookfast.example'] });

  const preview = await track({});
  assert.deepEqual([preview.body.toTrack, preview.body.toUpdate, preview.body.alreadyTracked, preview.body.runsPer30Days],
    [0, 2, 2, 0]);
  const confirmed = await track({ confirm: true, revision: 2 });
  assert.deepEqual([confirmed.body.tracked, confirmed.body.updated.map(item => item.question)], [[], [best, noShows]]);
  const after = (await request('GET', project + '/schedules')).body;
  assert.deepEqual(after.map(item => [item.id, item.nextRunAt]).sort(), before.map(item => [item.id, item.nextRunAt]).sort());
  const both = 'rival.example, bookfast.example';
  assert.deepEqual(after.map(item => item.input.comparisonDomains), [both, both]);
  const watched = (await request('GET', project + '/watchlist')).body;
  assert.deepEqual(watched.map(item => item.input.comparisonDomains), [both, both]);
  const read = (await request('GET', project + '/buyer-questions')).body;
  assert.deepEqual(read.questions.map(item => item.routes.map(route => route.enabled)), [[true], [true]]);

  const reminders = 'Which salon app sends reminders?';
  const unscheduled = await request('POST', project + '/watchlist', { providerId: 'brave-answers', capability: 'answers',
    kind: 'prompt', name: reminders, input: { prompt: reminders, brand: 'Slotwise' } });
  assert.equal(unscheduled.status, 201, JSON.stringify(unscheduled.body));
  await request('PUT', project + '/buyer-questions', { revision: 2, questions: [best, noShows, reminders],
    competitors: ['rival.example', 'bookfast.example'] });
  const resumed = await track({ confirm: true, revision: 3 });
  assert.deepEqual([resumed.body.toTrack, resumed.body.alreadyTracked, resumed.body.updated],
    [1, 2, []]);
  assert.deepEqual(resumed.body.tracked.map(item => [item.question, item.watchId]), [[reminders, unscheduled.body.id]]);
  assert.equal((await request('GET', project + '/watchlist')).body.length, 3);
  assert.equal((await request('GET', project + '/schedules')).body.length, 3);
  const reread = (await request('GET', project + '/buyer-questions')).body;
  assert.deepEqual(reread.questions[2].routes.map(route => [route.watchId, route.enabled]), [[unscheduled.body.id, true]]);
});

test('removing a question pauses the schedules that ask it', { timeout: 60000 }, async t => {
  const { request, project } = await start(t);
  const best = 'Which salon booking app is best?';
  const noShows = 'How do I cut salon no-shows?';
  const reminders = 'Which salon app sends reminders?';
  await request('PATCH', '/providers/brave-answers/settings', { credentials: { apiKey: 'test-key' } });
  const first = await request('PUT', project + '/buyer-questions', { revision: 0, questions: [best, noShows, reminders],
    competitors: [] });
  assert.equal(first.body.paused, 0);
  for (const intervalMinutes of [20160, 1440]) {
    await request('POST', project + '/buyer-questions/track', { providerId: 'brave-answers', intervalMinutes, confirm: true,
      revision: 1, options: { model: 'model-' + intervalMinutes } });
  }
  const daily = (await request('GET', project + '/schedules')).body.find(item => item.input.prompt === reminders
    && item.intervalMinutes === 1440);
  await request('PATCH', project + '/schedules/' + daily.id, { enabled: false });

  const kept = await request('PUT', project + '/buyer-questions', { revision: 1, questions: [best], competitors: [] });
  assert.equal(kept.status, 200, JSON.stringify(kept.body));
  assert.equal(kept.body.paused, 3);
  const states = (await request('GET', project + '/schedules')).body.map(item => [item.input.prompt, item.enabled]);
  assert.deepEqual(states.sort(), [[best, true], [best, true], [noShows, false], [noShows, false], [reminders, false],
    [reminders, false]].sort());
  const again = await request('PUT', project + '/buyer-questions', { revision: 2, questions: [best, noShows], competitors: [] });
  assert.equal(again.body.paused, 0);
  assert.deepEqual(again.body.questions[1].routes.map(route => route.enabled), [false, false]);
});

test('two confirms at once schedule each question once', { timeout: 60000 }, async t => {
  const { request, project, projectId, app } = await start(t);
  await request('PUT', project + '/buyer-questions', { revision: 0,
    questions: ['Which salon booking app is best?', 'How do I cut salon no-shows?'], competitors: [] });
  await request('PATCH', '/providers/brave-answers/settings', { credentials: { apiKey: 'test-key' } });
  // Called on the service, the two confirms interleave the way two requests do on a database server.
  const service = app.get(BuyerQuestionsService);
  const confirm = { providerId: 'brave-answers', intervalMinutes: 20160, confirm: true, revision: 1 };
  const both = await Promise.all([service.track('alpha', projectId, confirm), service.track('alpha', projectId, confirm)]);
  assert.deepEqual(both.map(item => item.tracked.length).toSorted(), [0, 2]);
  assert.deepEqual(both.map(item => item.alreadyTracked).toSorted(), [0, 2]);
  assert.equal((await request('GET', project + '/schedules')).body.length, 2);
  assert.equal((await request('GET', project + '/watchlist')).body.length, 2);
});

test('pages answers cite are listed by question, and a page can be read for the product', { timeout: 60000 }, async t => {
  const { request, project, beta } = await start(t);
  await request('PUT', project + '/buyer-questions', { revision: 0, questions: [],
    competitors: ['rival.example', 'bookfast.example'] });
  const base = { engine: 'Recorded engine', answer: 'A captured answer.', comparisonDomains: 'rival.example' };
  await capture(request, project, { ...base, prompt: 'Which salon booking app is best?', citations: [
    'https://blog.example.org/best-booking#:~:text=Slotwise', 'https://rival.example/pricing',
    'https://slotwise.example.com/features'] });
  await capture(request, project, { ...base, prompt: 'How do I cut salon no-shows?', citations: [
    'https://blog.example.org/best-booking', 'https://news.example.net/salons'] });
  await capture(request, project, { engine: 'Recorded engine', answer: 'An older answer.',
    prompt: 'Which salon app sends reminders?', citations: ['https://www.bookfast.example/compare'] });

  const listed = await request('GET', project + '/cited-pages');
  assert.equal(listed.status, 200, JSON.stringify(listed.body));
  assert.equal(listed.body.total, 5);
  const [top] = listed.body.pages;
  assert.equal(top.url, 'https://blog.example.org/best-booking');
  assert.deepEqual([top.questionCount, top.citations, top.owner, top.competitor, top.check],
    [2, 2, 'other', null, null]);
  assert.deepEqual(top.questions.toSorted(), ['How do I cut salon no-shows?', 'Which salon booking app is best?']);
  assert.deepEqual(top.engines, ['Recorded engine']);
  assert.match(top.pageId, /^[0-9a-f]{64}$/);
  const owners = await request('GET', project + '/cited-pages?owner=competitor');
  assert.deepEqual(owners.body.pages.map(page => [page.url, page.competitor]).sort(), [
    ['https://rival.example/pricing', 'rival.example'], ['https://www.bookfast.example/compare', 'bookfast.example']]);
  const own = await request('GET', project + '/cited-pages?owner=project&days=30');
  assert.deepEqual(own.body.pages.map(page => page.url), ['https://slotwise.example.com/features']);
  assert.equal((await request('GET', project + '/cited-pages?owner=someone')).status, 400);
  assert.equal((await request('GET', project + '/cited-pages?days=0')).status, 400);

  const checked = await request('POST', project + '/cited-pages/' + top.pageId + '/check');
  assert.equal(checked.status, 200, JSON.stringify(checked.body));
  assert.deepEqual({ ...checked.body.check, checkedAt: undefined }, { state: 'found', linksProduct: true,
    mentionsProduct: true, competitorsLinked: ['rival.example'], competitorsMentioned: [], checkedAt: undefined });
  const news = listed.body.pages.find(page => page.url === 'https://news.example.net/salons');
  const gone = await request('POST', project + '/cited-pages/' + news.pageId + '/check');
  assert.equal(gone.body.check.state, 'gone');
  const after = (await request('GET', project + '/cited-pages')).body.pages[0];
  assert.equal(after.check.linksProduct, true);
  assert.equal((await request('POST', project + '/cited-pages/' + 'a'.repeat(64) + '/check')).status, 404);
  assert.equal((await request('POST', project + '/cited-pages/' + top.pageId + '/check', undefined, beta)).status, 404);
});
