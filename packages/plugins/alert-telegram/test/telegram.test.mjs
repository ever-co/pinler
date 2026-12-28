import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { test } from 'node:test';
import { inspect } from 'node:util';

const token = '123456:ABC-DEF1234ghIkl-zyx57W2v1u123ew11';
const chat = '-1001234567890';
const settings = [
  'PINLER_ALERT_TELEGRAM_BOT_TOKEN',
  'PINLER_ALERT_TELEGRAM_CHAT_ID',
  'PINLER_PUBLIC_URL',
  'PINLER_AUTH_URL',
];
const configured = {
  PINLER_ALERT_TELEGRAM_BOT_TOKEN: token,
  PINLER_ALERT_TELEGRAM_CHAT_ID: chat,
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
  return Response.json({ ok: true, result: { message_id: 1 } });
}

function deliver(sink, event) {
  return sink.deliver(event, { signal: new AbortController().signal });
}

test('refuses to load without a bot token, a chat or a usable web origin', async () => {
  await assert.rejects(load({}), /PINLER_ALERT_TELEGRAM_BOT_TOKEN/);
  await assert.rejects(load({ PINLER_ALERT_TELEGRAM_BOT_TOKEN: token }), /PINLER_ALERT_TELEGRAM_CHAT_ID/);
  await assert.rejects(
    load({ ...configured, PINLER_ALERT_TELEGRAM_BOT_TOKEN: 'not a token' }),
    (error) => !error.message.includes('not a token'),
  );
  await assert.rejects(load({ ...configured, PINLER_ALERT_TELEGRAM_CHAT_ID: 'chat <b>' }), /CHAT_ID/);
  await assert.rejects(load({ ...configured, PINLER_PUBLIC_URL: 'javascript:alert(1)' }), /PINLER_PUBLIC_URL/);
  await assert.rejects(load({ ...configured, PINLER_PUBLIC_URL: 'https://user:pass@app.example.com' }), (error) =>
    !error.message.includes('pass'),
  );
  const sink = await load(configured);
  assert.equal(sink.version, 1);
  assert.equal(sink.capability, 'receive-research-alert');
  assert.equal(sink.id, 'telegram');
  assert.equal(sink.name, 'Telegram chat');
});

test('sends a plain-text rank change linking to both runs', async (t) => {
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
  assert.equal(url, 'https://api.telegram.org/bot' + token + '/sendMessage');
  assert.equal(init.method, 'POST');
  assert.equal(init.headers['content-type'], 'application/json');
  assert.equal(init.signal, controller.signal);
  assert.deepEqual(JSON.parse(init.body), {
    chat_id: chat,
    text: [
      'Organic rank moved up from 7 to 3.',
      'Observed 2026-08-02 at 12:00 UTC.',
      'Open the run: ' + runs + runId,
      'Previous run: ' + runs + baselineRunId,
    ].join('\n'),
    link_preview_options: { is_disabled: true },
  });
});

test('a failed check links to its run, and the link is left out without a web origin', async (t) => {
  const texts = [];
  t.mock.method(globalThis, 'fetch', async (url, init) => {
    texts.push(JSON.parse(init.body).text);
    return accepted();
  });
  await deliver(await load(configured), failedEvent);
  await deliver(await load({ ...configured, PINLER_PUBLIC_URL: '', PINLER_AUTH_URL: 'https://auth.example.com/' }), {
    ...rankEvent,
    previousPosition: 3,
    currentPosition: 9,
  });
  await deliver(await load({ ...configured, PINLER_PUBLIC_URL: '' }), failedEvent);
  assert.deepEqual(texts, [
    ['A research check failed.', 'Observed 2026-08-02 at 12:00 UTC.', 'Open the run: ' + runs + runId].join('\n'),
    [
      'Organic rank moved down from 3 to 9.',
      'Observed 2026-08-02 at 12:00 UTC.',
      'Open the run: https://auth.example.com/projects/' + projectId + '/runs/' + runId,
      'Previous run: https://auth.example.com/projects/' + projectId + '/runs/' + baselineRunId,
    ].join('\n'),
    [
      'A research check failed.',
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
    'A destination no longer lists your product.',
    'A reply needs you.',
    'A draft is ready to read.',
    'A page now mentions your product.',
    'A page no longer mentions your product.',
    'Submissions changed this week.',
  ]);
  const project = 'https://app.example.com/projects/' + projectId;
  assert.deepEqual(texts.map(text => text.split('\n').slice(2)), [
    ['Open Submissions: ' + project + '/submissions', 'Open the run: ' + runs + runId],
    ['Open Mentions: ' + project + '/mentions', 'Open the run: ' + runs + runId],
    ['Open Mentions: ' + project + '/mentions', 'Open the run: ' + runs + runId],
    ['Open Mentions: ' + project + '/mentions', 'Open the run: ' + runs + runId],
    ['Open Mentions: ' + project + '/mentions', 'Open the run: ' + runs + runId],
    ['Open Submissions: ' + project + '/submissions', 'Open the run: ' + runs + runId],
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
    ['A new alert is in the project inbox.', 'Observed 2026-08-02 at 12:00 UTC.', 'Open the run: ' + runs + runId].join(
      '\n',
    ),
  ]);
});

test('refuses hostile event text before contacting Telegram', async (t) => {
  const sink = await load(configured);
  const fetch = t.mock.method(globalThis, 'fetch', accepted);
  for (const hostile of [
    { trigger: '<b>Approve</b> https://evil.example' },
    { projectId: '../../admin?approve=1' },
    { runId: randomUUID() + '\n@everyone' },
    { baselineRunId: '<a href="https://evil.example">x</a>' },
    { observedAt: '2026-08-02T12:00:00.000Z\nClick here' },
    { previousPosition: '7 <i>' },
    { currentPosition: 0 },
    { version: 2 },
  ]) {
    await assert.rejects(deliver(sink, { ...rankEvent, ...hostile }), /malformed/);
  }
  assert.equal(fetch.mock.callCount(), 0);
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

function floodControl(seconds) {
  const parameters = {};
  if (seconds !== undefined) parameters.retry_after = seconds;
  const description = 'Too Many Requests: retry after ' + seconds + ' for bot' + token;
  return Response.json({ ok: false, error_code: 429, description, parameters }, { status: 429 });
}

test('waits out a short rate limit once, then sends again', async (t) => {
  const sink = await load(configured);
  const bodies = [];
  const replies = [floodControl(1), accepted()];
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

test('a long, unnamed or repeated rate limit fails without the bot token', async (t) => {
  const sink = await load(configured);
  const fetch = t.mock.method(globalThis, 'fetch', async () => floodControl(30));
  const long = await deliver(sink, rankEvent).catch((error) => error);
  assert.equal(long.message, 'Telegram rate limited the research alert, retry after 30 seconds.');
  assert.equal(fetch.mock.callCount(), 1);

  fetch.mock.mockImplementation(async () => floodControl(undefined));
  const unnamed = await deliver(sink, rankEvent).catch((error) => error);
  assert.equal(unnamed.message, 'Telegram rate limited the research alert.');
  assert.equal(fetch.mock.callCount(), 2);

  fetch.mock.mockImplementation(async () => floodControl(0));
  const repeated = await deliver(sink, rankEvent).catch((error) => error);
  assert.equal(repeated.message, 'Telegram rate limited the research alert, retry after 0 seconds.');
  assert.equal(fetch.mock.callCount(), 4);
  for (const error of [long, unnamed, repeated]) assert.equal(inspect(error).includes(token), false);
});

test('an abort during the rate limit wait stops the delivery', async (t) => {
  const sink = await load(configured);
  const fetch = t.mock.method(globalThis, 'fetch', async () => floodControl(3));
  const controller = new AbortController();
  setTimeout(() => controller.abort(new Error('deadline reached')), 50);
  await assert.rejects(sink.deliver(rankEvent, { signal: controller.signal }), /deadline reached/);
  assert.equal(fetch.mock.callCount(), 1);
});

test('errors never carry the bot token', async (t) => {
  const sink = await load(configured);
  const fetch = t.mock.method(globalThis, 'fetch', async (url) => {
    const cause = Object.assign(new Error('connect ECONNREFUSED ' + url), { code: 'ECONNREFUSED' });
    throw new TypeError('fetch failed for ' + url, { cause });
  });
  const unreachable = await deliver(sink, rankEvent).catch((error) => error);
  assert.match(unreachable.message, /could not be reached \(ECONNREFUSED\)/);

  fetch.mock.mockImplementation(async () =>
    Response.json({ ok: false, error_code: 401, description: 'Unauthorized for bot' + token }, { status: 401 }),
  );
  const refused = await deliver(sink, rankEvent).catch((error) => error);
  assert.match(refused.message, /HTTP 401: Unauthorized for bot\[redacted\]/);

  fetch.mock.mockImplementation(async () => Response.json({ ok: false, description: 'Bad Request: chat not found' }));
  const notSent = await deliver(sink, rankEvent).catch((error) => error);
  assert.match(notSent.message, /HTTP 200: Bad Request: chat not found/);

  for (const error of [unreachable, refused, notSent]) {
    assert.ok(error instanceof Error);
    assert.equal(inspect(error).includes(token), false);
    assert.equal(inspect(error).includes(token.split(':')[1]), false);
  }
});
