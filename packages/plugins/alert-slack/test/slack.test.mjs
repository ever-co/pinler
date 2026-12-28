import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { test } from 'node:test';
import { inspect } from 'node:util';

const secret = 'XXXXfixtureWebhookSecretXXXX';
const webhook = 'https://hooks.slack.com/services/T00000000/B00000000/' + secret;
const settings = ['PINLER_ALERT_SLACK_WEBHOOK_URL', 'PINLER_PUBLIC_URL', 'PINLER_AUTH_URL'];
const configured = {
  PINLER_ALERT_SLACK_WEBHOOK_URL: webhook,
  PINLER_PUBLIC_URL: 'https://app.example.com',
};

async function load(env) {
  const saved = settings.map((name) => [name, process.env[name]]);
  for (const name of settings) delete process.env[name];
  Object.assign(process.env, env);
  try {
    const module = await import(new URL('../index.mjs', import.meta.url).href + '?' + randomUUID());
    return module.default;
  } finally {
    for (const [name, value] of saved) {
      if (value === undefined) delete process.env[name];
      else process.env[name] = value;
    }
  }
}

const projectId = randomUUID();
const runId = randomUUID();
const baselineRunId = randomUUID();
const rankEvent = Object.freeze({
  version: 1,
  id: randomUUID(),
  projectId,
  runId,
  baselineRunId,
  trigger: 'rank-changed',
  observedAt: '2026-08-02T12:00:00.000Z',
  previousPosition: 7,
  currentPosition: 3,
});
const failedEvent = Object.freeze({
  ...rankEvent,
  baselineRunId: null,
  trigger: 'run-failed',
  previousPosition: null,
  currentPosition: null,
});
const runs = 'https://app.example.com/projects/' + projectId + '/runs/';

function accepted() {
  return new Response('ok');
}

function deliver(sink, event) {
  return sink.deliver(event, { signal: new AbortController().signal });
}

test('refuses to load without an HTTPS webhook or a usable web origin', async () => {
  await assert.rejects(load({}), /PINLER_ALERT_SLACK_WEBHOOK_URL/);
  await assert.rejects(
    load({ PINLER_ALERT_SLACK_WEBHOOK_URL: 'http://hooks.slack.com/services/T0/B0/' + secret }),
    (error) => /PINLER_ALERT_SLACK_WEBHOOK_URL/.test(error.message) && !error.message.includes(secret),
  );
  await assert.rejects(load({ PINLER_ALERT_SLACK_WEBHOOK_URL: 'not a url' }), /HTTPS address/);
  await assert.rejects(load({ ...configured, PINLER_PUBLIC_URL: 'ftp://app.example.com' }), /PINLER_PUBLIC_URL/);
  const sink = await load(configured);
  assert.equal(sink.version, 1);
  assert.equal(sink.capability, 'receive-research-alert');
  assert.equal(sink.id, 'slack');
  assert.equal(sink.name, 'Slack channel');
});

test('posts the documented text payload linking to both runs', async (t) => {
  const sink = await load(configured);
  const requests = [];
  t.mock.method(globalThis, 'fetch', async (url, init) => {
    requests.push({ url, init });
    return accepted();
  });
  const controller = new AbortController();
  await sink.deliver(rankEvent, { signal: controller.signal });
  assert.equal(requests.length, 1);
  const [{ url, init }] = requests;
  assert.equal(url, webhook);
  assert.equal(init.method, 'POST');
  assert.equal(init.headers['content-type'], 'application/json');
  assert.equal(init.signal, controller.signal);
  assert.deepEqual(JSON.parse(init.body), {
    text: [
      '*Organic rank moved up from 7 to 3*',
      'Observed 2026-08-02 at 12:00 UTC.',
      '<' + runs + runId + '|Open the run>',
      '<' + runs + baselineRunId + '|Previous run>',
    ].join('\n'),
  });
});

test('a failed check links to its run, and the link is left out without a web origin', async (t) => {
  const texts = [];
  t.mock.method(globalThis, 'fetch', async (url, init) => {
    texts.push(JSON.parse(init.body).text);
    return accepted();
  });
  await deliver(await load(configured), failedEvent);
  await deliver(await load({ ...configured, PINLER_PUBLIC_URL: '' }), failedEvent);
  assert.deepEqual(texts, [
    ['*A research check failed*', 'Observed 2026-08-02 at 12:00 UTC.', '<' + runs + runId + '|Open the run>'].join(
      '\n',
    ),
    [
      '*A research check failed*',
      'Observed 2026-08-02 at 12:00 UTC.',
      'Project ' + projectId + ', run ' + runId + '.',
    ].join('\n'),
  ]);
});

test('alerts Pinler raises itself arrive under their own headline, linking to where the person acts', async (t) => {
  const sink = await load(configured);
  const texts = [];
  t.mock.method(globalThis, 'fetch', async (url, init) => {
    texts.push(JSON.parse(init.body).text);
    return accepted();
  });
  await deliver(sink, { ...failedEvent, trigger: 'listing-removed' });
  await deliver(sink, { ...failedEvent, trigger: 'outreach-needs-you' });
  await deliver(sink, { ...failedEvent, trigger: 'pitch-drafted' });
  await deliver(sink, { ...failedEvent, trigger: 'mention-live' });
  await deliver(sink, { ...failedEvent, trigger: 'mention-removed' });
  await deliver(sink, { ...failedEvent, trigger: 'submissions-weekly' });
  assert.deepEqual(texts.map(text => text.split('\n')[0]), [
    '*A destination no longer lists your product*',
    '*A reply needs you*',
    '*A draft is ready to read*',
    '*A page now mentions your product*',
    '*A page no longer mentions your product*',
    '*Submissions changed this week*',
  ]);
  const project = 'https://app.example.com/projects/' + projectId;
  assert.deepEqual(texts.map(text => text.split('\n').slice(2)), [
    ['<' + project + '/submissions|Open Submissions>', '<' + runs + runId + '|Open the run>'],
    ['<' + project + '/mentions|Open Mentions>', '<' + runs + runId + '|Open the run>'],
    ['<' + project + '/mentions|Open Mentions>', '<' + runs + runId + '|Open the run>'],
    ['<' + project + '/mentions|Open Mentions>', '<' + runs + runId + '|Open the run>'],
    ['<' + project + '/mentions|Open Mentions>', '<' + runs + runId + '|Open the run>'],
    ['<' + project + '/submissions|Open Submissions>', '<' + runs + runId + '|Open the run>'],
  ]);
});

test('a trigger added after this sink arrives under a general headline', async (t) => {
  const sink = await load(configured);
  const texts = [];
  t.mock.method(globalThis, 'fetch', async (url, init) => {
    texts.push(JSON.parse(init.body).text);
    return accepted();
  });
  await deliver(sink, { ...failedEvent, trigger: 'budget-exceeded' });
  assert.deepEqual(texts, [
    [
      '*A new alert is in the project inbox*',
      'Observed 2026-08-02 at 12:00 UTC.',
      '<' + runs + runId + '|Open the run>',
    ].join('\n'),
  ]);
});

test('escapes Slack control characters and refuses hostile event text', async (t) => {
  const texts = [];
  const fetch = t.mock.method(globalThis, 'fetch', async (url, init) => {
    texts.push(JSON.parse(init.body).text);
    return accepted();
  });
  await deliver(await load({ ...configured, PINLER_PUBLIC_URL: 'https://research&co.example' }), failedEvent);
  assert.deepEqual(texts, [
    [
      '*A research check failed*',
      'Observed 2026-08-02 at 12:00 UTC.',
      '<https://research&amp;co.example/projects/' + projectId + '/runs/' + runId + '|Open the run>',
    ].join('\n'),
  ]);

  const sink = await load(configured);
  for (const hostile of [
    { trigger: '<!channel> approve' },
    { projectId: '<!here>' },
    { runId: randomUUID() + '|Approve>' },
    { baselineRunId: '<https://evil.example|Previous run>' },
    { observedAt: '*bold* 2026-08-02' },
    { previousPosition: '7&' },
    { currentPosition: -1 },
  ]) {
    await assert.rejects(deliver(sink, { ...rankEvent, ...hostile }), /malformed/);
  }
  assert.equal(fetch.mock.callCount(), 1);
});

test('stops when the delivery is aborted', async (t) => {
  const sink = await load(configured);
  const before = new AbortController();
  before.abort(new Error('deadline passed'));
  const fetch = t.mock.method(globalThis, 'fetch', accepted);
  await assert.rejects(sink.deliver(rankEvent, { signal: before.signal }), /deadline passed/);
  assert.equal(fetch.mock.callCount(), 0);

  const during = new AbortController();
  fetch.mock.mockImplementation(
    (url, init) =>
      new Promise((resolve, reject) => {
        init.signal.addEventListener('abort', () => reject(init.signal.reason), { once: true });
        during.abort(new Error('deadline reached'));
      }),
  );
  await assert.rejects(sink.deliver(rankEvent, { signal: during.signal }), /deadline reached/);
});

function rateLimit(seconds) {
  const headers = {};
  if (seconds !== undefined) headers['retry-after'] = String(seconds);
  return new Response('rate_limited', { status: 429, headers });
}

test('waits out a short rate limit once, then posts again', async (t) => {
  const sink = await load(configured);
  const bodies = [];
  const replies = [rateLimit(1), accepted()];
  t.mock.method(globalThis, 'fetch', async (url, init) => {
    bodies.push(init.body);
    return replies.shift();
  });
  const started = performance.now();
  await deliver(sink, rankEvent);
  assert.ok(performance.now() - started >= 900);
  assert.equal(bodies.length, 2);
  assert.equal(bodies[0], bodies[1]);
});

test('a long, unnamed or repeated rate limit fails without the webhook address', async (t) => {
  const sink = await load(configured);
  const fetch = t.mock.method(globalThis, 'fetch', async () => rateLimit(30));
  const long = await deliver(sink, rankEvent).catch((error) => error);
  assert.equal(long.message, 'Slack rate limited the research alert, retry after 30 seconds.');
  assert.equal(fetch.mock.callCount(), 1);

  fetch.mock.mockImplementation(async () => rateLimit(undefined));
  const unnamed = await deliver(sink, rankEvent).catch((error) => error);
  assert.equal(unnamed.message, 'Slack rate limited the research alert.');
  assert.equal(fetch.mock.callCount(), 2);

  fetch.mock.mockImplementation(async () => rateLimit(0));
  const repeated = await deliver(sink, rankEvent).catch((error) => error);
  assert.equal(repeated.message, 'Slack rate limited the research alert, retry after 0 seconds.');
  assert.equal(fetch.mock.callCount(), 4);
  for (const error of [long, unnamed, repeated]) assert.equal(inspect(error).includes(secret), false);
});

test('an abort during the rate limit wait stops the delivery', async (t) => {
  const sink = await load(configured);
  const fetch = t.mock.method(globalThis, 'fetch', async () => rateLimit(3));
  const controller = new AbortController();
  setTimeout(() => controller.abort(new Error('deadline reached')), 50);
  await assert.rejects(sink.deliver(rankEvent, { signal: controller.signal }), /deadline reached/);
  assert.equal(fetch.mock.callCount(), 1);
});

test('errors never carry the webhook address', async (t) => {
  const sink = await load(configured);
  const fetch = t.mock.method(globalThis, 'fetch', async (url) => {
    const cause = Object.assign(new Error('getaddrinfo ENOTFOUND ' + url), { code: 'ENOTFOUND' });
    throw new TypeError('fetch failed for ' + url, { cause });
  });
  const unreachable = await deliver(sink, rankEvent).catch((error) => error);
  assert.match(unreachable.message, /could not be reached \(ENOTFOUND\)/);

  fetch.mock.mockImplementation(async () => new Response('channel_not_found', { status: 404 }));
  const refused = await deliver(sink, rankEvent).catch((error) => error);
  assert.match(refused.message, /HTTP 404: channel_not_found\.$/);

  fetch.mock.mockImplementation(async () => new Response('no such hook ' + webhook, { status: 403 }));
  const echoed = await deliver(sink, rankEvent).catch((error) => error);
  assert.match(echoed.message, /HTTP 403\.$/);

  for (const error of [unreachable, refused, echoed]) {
    assert.ok(error instanceof Error);
    assert.equal(inspect(error).includes(secret), false);
    assert.equal(inspect(error).includes('hooks.slack.com'), false);
  }
});
