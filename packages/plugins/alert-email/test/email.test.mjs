import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { once } from 'node:events';
import { createServer } from 'node:net';
import { test } from 'node:test';
import { inspect } from 'node:util';
import nodemailer from 'nodemailer';

const password = 'fixture-smtp-password';
const smtpUrl = 'smtps://alerts:' + password + '@mail.example.com:465';
const signInUrl = 'smtp://sign-in:fixture-sign-in-password@auth-mail.example.com:587';
const settings = [
  'PINLER_ALERT_EMAIL_SMTP_URL',
  'PINLER_ALERT_EMAIL_FROM',
  'PINLER_AUTH_SMTP_URL',
  'PINLER_AUTH_EMAIL_FROM',
  'PINLER_ALERT_EMAIL_TO',
  'PINLER_PUBLIC_URL',
  'PINLER_AUTH_URL',
];
const signInSender = {
  PINLER_AUTH_SMTP_URL: signInUrl,
  PINLER_AUTH_EMAIL_FROM: 'Pinler sign-in <sign-in@example.com>',
};
const configured = {
  PINLER_ALERT_EMAIL_SMTP_URL: smtpUrl,
  PINLER_ALERT_EMAIL_FROM: 'Pinler <research@example.com>',
  PINLER_ALERT_EMAIL_TO: 'marie@example.com, ops@example.com',
  PINLER_PUBLIC_URL: 'https://app.example.com',
};
const realCreateTransport = nodemailer.createTransport;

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
const footer = 'This address is on the research alert list of a Pinler workspace.';

function standIn(t, send) {
  const transports = [];
  const createTransport = t.mock.method(nodemailer, 'createTransport', (url, options) => {
    const transport = { url, options, messages: [], closed: false };
    transport.sendMail = async (message) => {
      transport.messages.push(message);
      return send(message);
    };
    transport.close = () => {
      transport.closed = true;
    };
    transports.push(transport);
    return transport;
  });
  return { transports, createTransport };
}

function deliver(sink, event) {
  return sink.deliver(event, { signal: new AbortController().signal });
}

test('refuses to load without a mail sender, recipients or a usable web origin', async () => {
  const { PINLER_ALERT_EMAIL_SMTP_URL, PINLER_ALERT_EMAIL_FROM, ...withoutSender } = configured;
  await assert.rejects(load(withoutSender), /PINLER_ALERT_EMAIL_SMTP_URL and PINLER_ALERT_EMAIL_FROM/);
  await assert.rejects(
    load({ ...withoutSender, PINLER_ALERT_EMAIL_SMTP_URL: '', PINLER_ALERT_EMAIL_FROM: '' }),
    /PINLER_ALERT_EMAIL_FROM/,
  );
  await assert.rejects(
    load({ ...configured, ...signInSender, PINLER_ALERT_EMAIL_FROM: '' }),
    /PINLER_ALERT_EMAIL_FROM/,
  );
  await assert.rejects(
    load({ ...configured, PINLER_ALERT_EMAIL_SMTP_URL: 'https://alerts:' + password + '@mail.example.com' }),
    (error) => /PINLER_ALERT_EMAIL_SMTP_URL/.test(error.message) && !error.message.includes(password),
  );
  await assert.rejects(load({ ...configured, PINLER_ALERT_EMAIL_TO: '' }), /PINLER_ALERT_EMAIL_TO/);
  await assert.rejects(
    load({ ...configured, PINLER_ALERT_EMAIL_TO: 'marie@example.com, Ops <ops@example.com>' }),
    /PINLER_ALERT_EMAIL_TO/,
  );
  await assert.rejects(
    load({ ...configured, PINLER_ALERT_EMAIL_TO: 'marie@example.com\r\nBcc: all@example.com' }),
    /PINLER_ALERT_EMAIL_TO/,
  );
  await assert.rejects(load({ ...configured, PINLER_PUBLIC_URL: 'mailto:research@example.com' }), /PINLER_PUBLIC_URL/);
  const sink = await load(configured);
  assert.equal(sink.version, 1);
  assert.equal(sink.capability, 'receive-research-alert');
  assert.equal(sink.id, 'email');
  assert.equal(sink.name, 'Email');
});

test('uses its own sender, and the sign-in sender only when its own settings are unset', async (t) => {
  const { transports } = standIn(t, async () => ({}));
  const { PINLER_ALERT_EMAIL_SMTP_URL, PINLER_ALERT_EMAIL_FROM, ...recipientsOnly } = configured;
  await deliver(await load(configured), failedEvent);
  await deliver(await load({ ...configured, ...signInSender }), failedEvent);
  await deliver(await load({ ...recipientsOnly, ...signInSender }), failedEvent);
  await deliver(
    await load({ ...recipientsOnly, ...signInSender, PINLER_ALERT_EMAIL_SMTP_URL: '', PINLER_ALERT_EMAIL_FROM: '' }),
    failedEvent,
  );
  assert.deepEqual(
    transports.map((transport) => [transport.url, transport.messages[0].from]),
    [
      [smtpUrl, 'Pinler <research@example.com>'],
      [smtpUrl, 'Pinler <research@example.com>'],
      [signInUrl, 'Pinler sign-in <sign-in@example.com>'],
      [signInUrl, 'Pinler sign-in <sign-in@example.com>'],
    ],
  );
});

test('mails a rank change to every recipient through its SMTP transport', async (t) => {
  const sink = await load(configured);
  const { transports } = standIn(t, async () => ({ messageId: 'sent' }));
  const controller = new AbortController();
  await sink.deliver(rankEvent, { signal: controller.signal });
  assert.equal(transports.length, 1);
  const [transport] = transports;
  assert.equal(transport.url, smtpUrl);
  assert.deepEqual(transport.options, { disableFileAccess: true, disableUrlAccess: true });
  assert.equal(transport.closed, true);
  const [message] = transport.messages;
  assert.equal(message.signal, controller.signal);
  assert.deepEqual(
    { ...message, signal: undefined },
    {
      from: 'Pinler <research@example.com>',
      to: [
        { name: '', address: 'marie@example.com' },
        { name: '', address: 'ops@example.com' },
      ],
      subject: 'Pinler alert: Organic rank moved up from 7 to 3',
      text: [
        'Organic rank moved up from 7 to 3.',
        'Observed 2026-08-02 at 12:00 UTC.',
        '',
        'Open the run: ' + runs + runId,
        'Previous run: ' + runs + baselineRunId,
        '',
        footer,
      ].join('\n'),
      messageId: '<' + rankEvent.id + '@research-alerts.pinler>',
      headers: { 'Auto-Submitted': 'auto-generated' },
      signal: undefined,
    },
  );
});

test('a failed check links to its run, and the link is left out without a web origin', async (t) => {
  const { transports } = standIn(t, async () => ({}));
  await deliver(await load(configured), failedEvent);
  await deliver(await load({ ...configured, PINLER_PUBLIC_URL: '' }), failedEvent);
  assert.deepEqual(
    transports.map((transport) => [transport.messages[0].subject, transport.messages[0].text]),
    [
      [
        'Pinler alert: A research check failed',
        ['A research check failed.', 'Observed 2026-08-02 at 12:00 UTC.', '', 'Open the run: ' + runs + runId, '', footer].join(
          '\n',
        ),
      ],
      [
        'Pinler alert: A research check failed',
        [
          'A research check failed.',
          'Observed 2026-08-02 at 12:00 UTC.',
          '',
          'Project ' + projectId + ', run ' + runId + '.',
          '',
          footer,
        ].join('\n'),
      ],
    ],
  );
});

test('a trigger added after this sink arrives under a general headline', async (t) => {
  const { transports } = standIn(t, async () => ({}));
  await deliver(await load(configured), { ...failedEvent, trigger: 'budget-exceeded' });
  const [message] = transports[0].messages;
  assert.equal(message.subject, 'Pinler alert: A new alert is in the project inbox');
  assert.equal(message.text.split('\n')[3], 'Open the run: ' + runs + runId);
});

test('alerts Pinler raises itself arrive under their own headline, linking to where the person acts', async (t) => {
  const { transports } = standIn(t, async () => ({}));
  const sink = await load(configured);
  await deliver(sink, { ...failedEvent, trigger: 'listing-removed' });
  await deliver(sink, { ...failedEvent, trigger: 'outreach-needs-you' });
  await deliver(sink, { ...failedEvent, trigger: 'pitch-drafted' });
  await deliver(sink, { ...failedEvent, trigger: 'mention-live' });
  await deliver(sink, { ...failedEvent, trigger: 'mention-removed' });
  await deliver(sink, { ...failedEvent, trigger: 'submissions-weekly' });
  assert.deepEqual(transports.flatMap(transport => transport.messages).map(message => message.subject), [
    'Pinler alert: A destination no longer lists your product',
    'Pinler alert: A reply needs you',
    'Pinler alert: A draft is ready to read',
    'Pinler alert: A page now mentions your product',
    'Pinler alert: A page no longer mentions your product',
    'Pinler alert: Submissions changed this week',
  ]);
  const project = 'https://app.example.com/projects/' + projectId;
  const messages = transports.flatMap(transport => transport.messages);
  const links = messages.map(message => message.text.split('\n').slice(3, 5));
  assert.deepEqual(links, [
    ['Open Submissions: ' + project + '/submissions', 'Open the run: ' + runs + runId],
    ['Open Mentions: ' + project + '/mentions', 'Open the run: ' + runs + runId],
    ['Open Mentions: ' + project + '/mentions', 'Open the run: ' + runs + runId],
    ['Open Mentions: ' + project + '/mentions', 'Open the run: ' + runs + runId],
    ['Open Mentions: ' + project + '/mentions', 'Open the run: ' + runs + runId],
    ['Open Submissions: ' + project + '/submissions', 'Open the run: ' + runs + runId],
  ]);
});

test('the composed message keeps one subject line and a stable message ID', async (t) => {
  const sink = await load(configured);
  const raw = [];
  t.mock.method(nodemailer, 'createTransport', () => {
    const composer = realCreateTransport({ streamTransport: true, buffer: true, newline: 'unix' });
    return {
      sendMail: async (message) => {
        raw.push((await composer.sendMail(message)).message.toString());
      },
      close: () => composer.close(),
    };
  });
  await deliver(sink, rankEvent);
  await deliver(sink, rankEvent);
  assert.equal(raw[0].split('\n\n')[0].replace(/^Date: .*$/m, ''), raw[1].split('\n\n')[0].replace(/^Date: .*$/m, ''));
  const headers = raw[0].split('\n\n')[0];
  assert.match(headers, /^Subject: Pinler alert: Organic rank moved up from 7 to 3$/m);
  assert.match(headers, new RegExp('^Message-ID: <' + rankEvent.id + '@research-alerts\\.pinler>$', 'm'));
  assert.match(headers, /^To: marie@example\.com, ops@example\.com$/m);
  assert.match(headers, /^Auto-Submitted: auto-generated$/m);
  const body = raw[0].split('\n\n').slice(1).join('\n\n').replaceAll('=\n', '');
  assert.ok(body.includes('Open the run: ' + runs + runId));
});

test('refuses hostile event text before contacting the mail server', async (t) => {
  const sink = await load(configured);
  const { createTransport } = standIn(t, async () => ({}));
  for (const hostile of [
    { trigger: 'run-failed\r\nBcc: everyone@example.com' },
    { projectId: '<script>alert(1)</script>' },
    { runId: '../../settings?approve=1' },
    { baselineRunId: 'https://evil.example' },
    { observedAt: '2026-08-02T12:00:00.000Z\r\nSubject: Approve now' },
    { previousPosition: 7.5 },
    { currentPosition: '3\r\nX-Header: 1' },
    { id: 'not-a-uuid' },
  ]) {
    await assert.rejects(deliver(sink, { ...rankEvent, ...hostile }), /malformed/);
  }
  assert.equal(createTransport.mock.callCount(), 0);
});

test('stops when the delivery is aborted', async (t) => {
  const sink = await load(configured);
  const before = new AbortController();
  before.abort(new Error('deadline passed'));
  const during = new AbortController();
  const { createTransport, transports } = standIn(
    t,
    (message) =>
      new Promise((resolve, reject) => {
        message.signal.addEventListener('abort', () => reject(new Error('Message sending aborted')), { once: true });
        during.abort(new Error('deadline reached'));
      }),
  );
  await assert.rejects(sink.deliver(rankEvent, { signal: before.signal }), /deadline passed/);
  assert.equal(createTransport.mock.callCount(), 0);

  await assert.rejects(sink.deliver(rankEvent, { signal: during.signal }), /deadline reached/);
  assert.equal(transports[0].closed, true);
});

test('an abort closes a silent SMTP connection', async (t) => {
  const sockets = [];
  const server = createServer((socket) => sockets.push(socket));
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  t.after(() => server.close());
  const sink = await load({ ...configured, PINLER_ALERT_EMAIL_SMTP_URL: 'smtp://127.0.0.1:' + server.address().port });
  const controller = new AbortController();
  server.once('connection', () => setTimeout(() => controller.abort(new Error('deadline reached')), 20));
  await assert.rejects(sink.deliver(rankEvent, { signal: controller.signal }), /deadline reached/);
  assert.equal(sockets.length, 1);
  await once(sockets[0], 'close');
});

test('errors never carry the SMTP password or the mail server reply', async (t) => {
  const sink = await load(configured);
  const { transports } = standIn(t, async () => {
    throw Object.assign(new Error('Invalid login: 535 rejected for ' + smtpUrl), { code: 'EAUTH', responseCode: 535 });
  });
  const refused = await deliver(sink, rankEvent).catch((error) => error);
  assert.equal(refused.message, 'The mail server did not accept the research alert (EAUTH 535).');
  assert.equal(transports[0].closed, true);
  assert.equal(inspect(refused).includes(password), false);
  assert.equal(inspect(refused).includes('mail.example.com'), false);
});
