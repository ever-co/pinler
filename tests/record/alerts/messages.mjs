// SPDX-License-Identifier: Apache-2.0
// T906: the messages of the three message channels for every kind, an unknown ninth, with and without a web address and
// an earlier run, and the event check they share. Each case is one delivery of the old module with made-up settings.
import { deliverByMail, deliverOverWeb } from './deliver.mjs';
import { acceptedOddEvents, eventOf, kinds, laterKind, malformedEvents } from './events.mjs';

export const madeUp = {
  webhook: 'https://hooks.chat.example/services/made-up-golden-hook',
  token: '4242:made-up-golden-token',
  chat: '-1004242',
  smtp: 'smtp://mail.example.com:587',
  from: 'Pinler <alerts@example.com>',
  to: 'marie@example.com, ops@example.com',
  app: 'https://app.example.com',
};

export const channels = {
  email: {
    folder: 'alert-email',
    from: 'packages/plugins/alert-email/index.mjs',
    settings: { PINLER_ALERT_EMAIL_SMTP_URL: madeUp.smtp, PINLER_ALERT_EMAIL_FROM: madeUp.from, PINLER_ALERT_EMAIL_TO: madeUp.to },
  },
  slack: {
    folder: 'alert-slack',
    from: 'packages/plugins/alert-slack/index.mjs',
    settings: { PINLER_ALERT_SLACK_WEBHOOK_URL: madeUp.webhook },
    accepted: { status: 200, body: 'ok' },
  },
  telegram: {
    folder: 'alert-telegram',
    from: 'packages/plugins/alert-telegram/index.mjs',
    settings: { PINLER_ALERT_TELEGRAM_BOT_TOKEN: madeUp.token, PINLER_ALERT_TELEGRAM_CHAT_ID: madeUp.chat },
    accepted: { status: 200, json: { ok: true, result: { message_id: 1 } } },
  },
};

// Where the links point: the address the channel reads, and how the old code turns it into an origin.
export const webAddresses = [
  ['no web address', {}],
  ['PINLER_PUBLIC_URL', { PINLER_PUBLIC_URL: madeUp.app }],
  ['PINLER_AUTH_URL alone', { PINLER_AUTH_URL: 'https://auth.example.com/' }],
  ['both, the public one wins', { PINLER_PUBLIC_URL: madeUp.app, PINLER_AUTH_URL: 'https://auth.example.com' }],
  ['an empty public one falls back', { PINLER_PUBLIC_URL: '', PINLER_AUTH_URL: 'https://auth.example.com' }],
  ['path, query and fragment are dropped', { PINLER_PUBLIC_URL: 'https://app.example.com/base/path/?view=1#top' }],
  ['capitals and the default port', { PINLER_PUBLIC_URL: 'HTTPS://App.Example.COM:443/' }],
  ['another port', { PINLER_PUBLIC_URL: 'https://app.example.com:8443' }],
  ['plain http on a local name', { PINLER_PUBLIC_URL: 'http://localhost:3000' }],
  ['a host that is not Latin', { PINLER_PUBLIC_URL: 'https://bücher.example' }],
  ['an ampersand in the host', { PINLER_PUBLIC_URL: 'https://research&co.example' }],
  ['spaces around the address', { PINLER_PUBLIC_URL: '  https://app.example.com  ' }],
];

function messageCases() {
  const cases = [];
  for (const trigger of [...kinds, laterKind]) {
    for (const [where, settings] of webAddresses.slice(0, 2)) {
      for (const earlierRun of [false, true]) {
        const earlier = earlierRun ? 'with an earlier run' : 'without an earlier run';
        cases.push({ name: trigger + ', ' + where + ', ' + earlier, settings, event: eventOf(trigger, { earlierRun }) });
      }
    }
  }
  for (const [where, settings] of webAddresses.slice(2)) {
    cases.push({ name: 'run-failed, ' + where, settings, event: eventOf('run-failed') });
    cases.push({ name: 'rank-changed, ' + where, settings, event: eventOf('rank-changed', { earlierRun: true }) });
  }
  const ranks = [[7, 3, 'up'], [3, 9, 'down'], [5, 5, 'equal'], [1, 2147483647, 'to the largest position of the old table']];
  for (const [previous, current, what] of ranks) {
    const event = eventOf('rank-changed', { earlierRun: true, previous, current });
    cases.push({ name: 'rank-changed, ' + what, settings: webAddresses[1][1], event });
  }
  for (const [what, change] of acceptedOddEvents) {
    const event = { ...eventOf(change.trigger ?? 'rank-changed', { earlierRun: true }), ...change };
    cases.push({ name: 'accepted: ' + what, settings: webAddresses[1][1], event });
  }
  return cases;
}

function malformedCases() {
  const cases = [];
  for (const [what, change] of malformedEvents) {
    cases.push({ name: what, settings: webAddresses[1][1], event: { ...eventOf('rank-changed', { earlierRun: true }), ...change } });
  }
  return cases;
}

async function deliverOne(tools, channel, item, script) {
  const settings = { ...channels[channel].settings, ...item.settings };
  if (channel === 'email') return deliverByMail(tools.oldPath, settings, item.event, script);
  const answers = [channels[channel].accepted];
  return deliverOverWeb(tools.oldPath, channels[channel].folder, settings, item.event, { answers, ...script });
}

const moment = '2026-08-03T12:00:05.000Z';

export async function caseLines(tools, channel, items, script) {
  const lines = [];
  for (const item of items) {
    const output = await tools.during({ moment }, () => deliverOne(tools, channel, item, script));
    lines.push({ name: item.name, input: [{ settings: item.settings, event: item.event }], output });
  }
  return lines;
}

export function caseFile(from, notes, cases) {
  const lines = cases.map((item) => JSON.stringify(item));
  return '{\n"from": ' + JSON.stringify(from) + ',\n"notes": ' + JSON.stringify(notes) + ',\n"cases": [\n' +
    lines.join(',\n') + '\n]\n}\n';
}

const messageNotes = [
  'Each case delivers one event through the old module, loaded with the channel settings of `channels` plus `settings`.',
  'The clock stands at ' + moment + '. `output` holds what the module sent, or `error` when it refused.',
];

export async function messageFiles(tools) {
  const counts = {};
  const items = messageCases();
  const refused = malformedCases();
  for (const channel of Object.keys(channels)) {
    const from = [channels[channel].from];
    const script = channel === 'email' ? { raw: true } : {};
    const sent = await caseLines(tools, channel, items, script);
    tools.file(channel + '-messages.json', caseFile(from, [...messageNotes, 'Settings of the channel: ' +
      JSON.stringify(channels[channel].settings)], sent));
    const checked = await caseLines(tools, channel, refused, script);
    tools.file(channel + '-event-check.json', caseFile(from, [...messageNotes,
      'Every case changes one value of a rank change with an earlier run; the module refuses it before it sends anything.'], checked));
    counts[channel + '-messages'] = sent.length;
    counts[channel + '-event-check'] = checked.length;
  }
  return counts;
}
