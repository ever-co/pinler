// SPDX-License-Identifier: Apache-2.0
// T906 and T912 to T914: how the three message channels start with each setting, and how a delivery ends when the server
// refuses, limits, cannot be reached or the deadline comes. Each case runs the old module once.
import { deliverByMail, deliverOverWeb } from './deliver.mjs';
import { eventOf } from './events.mjs';
import { caseFile, channels, madeUp } from './messages.mjs';

const rankEvent = eventOf('rank-changed', { earlierRun: true });
const failedEvent = eventOf('run-failed');
const app = { PINLER_PUBLIC_URL: madeUp.app };

const signIn = { PINLER_AUTH_SMTP_URL: 'smtp://sign-in.example.com:587', PINLER_AUTH_EMAIL_FROM: 'Pinler sign-in <sign-in@example.com>' };
const own = { PINLER_ALERT_EMAIL_SMTP_URL: madeUp.smtp, PINLER_ALERT_EMAIL_FROM: madeUp.from };
const to = { PINLER_ALERT_EMAIL_TO: madeUp.to };

// Shared by the three channels: the address the links are made from.
const originStarts = [
  ['web address mailto:', { PINLER_PUBLIC_URL: 'mailto:alerts@example.com' }],
  ['web address ftp:', { PINLER_PUBLIC_URL: 'ftp://app.example.com' }],
  ['web address javascript:', { PINLER_PUBLIC_URL: 'javascript:alert(1)' }],
  ['web address with a name and a password', { PINLER_PUBLIC_URL: 'https://user:made-up@app.example.com' }],
  ['web address with a name only', { PINLER_PUBLIC_URL: 'https://user@app.example.com' }],
  ['web address without a scheme', { PINLER_PUBLIC_URL: 'app.example.com' }],
  ['web address of spaces', { PINLER_PUBLIC_URL: '   ' }],
  ['a wrong sign-in address is named as the public one', { PINLER_AUTH_URL: 'mailto:alerts@example.com' }],
  ['a wrong sign-in address does not count when the public one is good', { ...app, PINLER_AUTH_URL: 'not an address' }],
  ['web address in capitals HTTP:', { PINLER_PUBLIC_URL: 'HTTP://APP.EXAMPLE.COM' }],
];

const emailStarts = [
  ['its own sender', { ...own, ...to }],
  ['its own sender wins over the sign-in sender', { ...own, ...signIn, ...to }],
  ['the sign-in sender when both own settings are unset', { ...signIn, ...to }],
  ['the sign-in sender when both own settings are empty', { ...signIn, ...to, PINLER_ALERT_EMAIL_SMTP_URL: '', PINLER_ALERT_EMAIL_FROM: '' }],
  ['the sign-in sender when both own settings are spaces', { ...signIn, ...to, PINLER_ALERT_EMAIL_SMTP_URL: ' ', PINLER_ALERT_EMAIL_FROM: '  ' }],
  ['own address alone, with the sign-in sender', { ...signIn, ...to, PINLER_ALERT_EMAIL_SMTP_URL: madeUp.smtp }],
  ['own sender alone, with the sign-in sender', { ...signIn, ...to, PINLER_ALERT_EMAIL_FROM: madeUp.from }],
  ['no sender at all', { ...to }],
  ['sign-in address without its sender', { ...to, PINLER_AUTH_SMTP_URL: signIn.PINLER_AUTH_SMTP_URL }],
  ['address smtps:', { ...own, ...to, PINLER_ALERT_EMAIL_SMTP_URL: 'smtps://mail.example.com:465' }],
  ['address direct:', { ...own, ...to, PINLER_ALERT_EMAIL_SMTP_URL: 'direct:' }],
  ['address in capitals', { ...own, ...to, PINLER_ALERT_EMAIL_SMTP_URL: 'SMTP://MAIL.EXAMPLE.COM:25' }],
  ['address with spaces around', { ...own, ...to, PINLER_ALERT_EMAIL_SMTP_URL: '  smtp://mail.example.com:587  ' }],
  ['address https:', { ...own, ...to, PINLER_ALERT_EMAIL_SMTP_URL: 'https://mail.example.com' }],
  ['address without a scheme', { ...own, ...to, PINLER_ALERT_EMAIL_SMTP_URL: 'mail.example.com:25' }],
  ['address smtp without a colon', { ...own, ...to, PINLER_ALERT_EMAIL_SMTP_URL: 'smtp' }],
  ['sender that is any text', { ...own, ...to, PINLER_ALERT_EMAIL_FROM: 'x' }],
  ['sender with a name that is not Latin', { ...own, ...to, PINLER_ALERT_EMAIL_FROM: 'Пинлер Ελλάδα <alerts@example.com>' }],
  ['no recipients', { ...own }],
  ['recipients of commas and spaces', { ...own, PINLER_ALERT_EMAIL_TO: ' , ,' }],
  ['one recipient', { ...own, PINLER_ALERT_EMAIL_TO: 'marie@example.com' }],
  ['empty entries are skipped', { ...own, PINLER_ALERT_EMAIL_TO: 'marie@example.com,, ops@example.com ,' }],
  ['a recipient with a name', { ...own, PINLER_ALERT_EMAIL_TO: 'marie@example.com, Ops <ops@example.com>' }],
  ['a recipient with a line break', { ...own, PINLER_ALERT_EMAIL_TO: 'marie@example.com\r\nBcc: all@example.com' }],
  ['a recipient without a dot', { ...own, PINLER_ALERT_EMAIL_TO: 'marie@localhost' }],
  ['a recipient with two at signs', { ...own, PINLER_ALERT_EMAIL_TO: 'marie@@example.com' }],
  ['a recipient with a semicolon', { ...own, PINLER_ALERT_EMAIL_TO: 'marie;ops@example.com' }],
  ['recipients that are not Latin', { ...own, PINLER_ALERT_EMAIL_TO: 'zoë@example.com, marie@bücher.example, 用户@例子.example' }],
  ['the same recipient twice', { ...own, PINLER_ALERT_EMAIL_TO: 'marie@example.com, marie@example.com' }],
  ['no sender and no recipients: the sender is named first', {}],
  ['a wrong web address and no recipients: the recipients are named first', { ...own, PINLER_PUBLIC_URL: 'ftp://x.example' }],
  ...originStarts.map(([name, settings]) => [name, { ...own, ...to, ...settings }]),
];

const slackStarts = [
  ['an https address', { PINLER_ALERT_SLACK_WEBHOOK_URL: madeUp.webhook }],
  ['no address', {}],
  ['an empty address', { PINLER_ALERT_SLACK_WEBHOOK_URL: '' }],
  ['an http address', { PINLER_ALERT_SLACK_WEBHOOK_URL: 'http://hooks.chat.example/services/made-up-golden-hook' }],
  ['not an address', { PINLER_ALERT_SLACK_WEBHOOK_URL: 'not a url' }],
  ['an address with a name and a password', { PINLER_ALERT_SLACK_WEBHOOK_URL: 'https://user:made-up@hooks.chat.example/x' }],
  ['an address with spaces around', { PINLER_ALERT_SLACK_WEBHOOK_URL: '  ' + madeUp.webhook + '  ' }],
  ['an address in capitals', { PINLER_ALERT_SLACK_WEBHOOK_URL: 'HTTPS://HOOKS.CHAT.EXAMPLE/Services/Made-Up' }],
  ['an address with a query', { PINLER_ALERT_SLACK_WEBHOOK_URL: madeUp.webhook + '?channel=alerts#x' }],
  ['an address on a private host', { PINLER_ALERT_SLACK_WEBHOOK_URL: 'https://10.0.0.7/hook' }],
  ['an address that is not Latin', { PINLER_ALERT_SLACK_WEBHOOK_URL: 'https://крюк.example/путь' }],
  ['no address and a wrong web address: the address is named first', { PINLER_PUBLIC_URL: 'ftp://x.example' }],
  ...originStarts.map(([name, settings]) => [name, { PINLER_ALERT_SLACK_WEBHOOK_URL: madeUp.webhook, ...settings }]),
];

const chat = { PINLER_ALERT_TELEGRAM_CHAT_ID: madeUp.chat };
const token = { PINLER_ALERT_TELEGRAM_BOT_TOKEN: madeUp.token };
const telegramStarts = [
  ['token and chat', { ...token, ...chat }],
  ['no token', { ...chat }],
  ['no chat', { ...token }],
  ['neither: the token is named first', {}],
  ['token that is not one', { ...chat, PINLER_ALERT_TELEGRAM_BOT_TOKEN: 'not a token' }],
  ['token without its secret part', { ...chat, PINLER_ALERT_TELEGRAM_BOT_TOKEN: '4242:' }],
  ['token without its number', { ...chat, PINLER_ALERT_TELEGRAM_BOT_TOKEN: ':made-up' }],
  ['token with letters for the number', { ...chat, PINLER_ALERT_TELEGRAM_BOT_TOKEN: 'abc:made-up' }],
  ['token with a space inside', { ...chat, PINLER_ALERT_TELEGRAM_BOT_TOKEN: '4242:made up' }],
  ['token with a letter that is not Latin', { ...chat, PINLER_ALERT_TELEGRAM_BOT_TOKEN: '4242:mädeup' }],
  ['token with spaces around', { ...chat, PINLER_ALERT_TELEGRAM_BOT_TOKEN: '  ' + madeUp.token + '  ' }],
  ['token with dashes and underscores', { ...chat, PINLER_ALERT_TELEGRAM_BOT_TOKEN: '4242:a-b_c' }],
  ['chat of a group', { ...token, PINLER_ALERT_TELEGRAM_CHAT_ID: '-1001234' }],
  ['chat of a person', { ...token, PINLER_ALERT_TELEGRAM_CHAT_ID: '1234' }],
  ['chat by name', { ...token, PINLER_ALERT_TELEGRAM_CHAT_ID: '@golden_alerts' }],
  ['chat by name with a dash', { ...token, PINLER_ALERT_TELEGRAM_CHAT_ID: '@golden-alerts' }],
  ['chat of an at sign alone', { ...token, PINLER_ALERT_TELEGRAM_CHAT_ID: '@' }],
  ['chat with two minus signs', { ...token, PINLER_ALERT_TELEGRAM_CHAT_ID: '--1' }],
  ['chat with markup', { ...token, PINLER_ALERT_TELEGRAM_CHAT_ID: 'chat <b>' }],
  ['chat by a name that is not Latin', { ...token, PINLER_ALERT_TELEGRAM_CHAT_ID: '@канал' }],
  ['chat by a name with one accented letter', { ...token, PINLER_ALERT_TELEGRAM_CHAT_ID: '@golden_é' }],
  ['chat with spaces around', { ...token, PINLER_ALERT_TELEGRAM_CHAT_ID: '  @golden_alerts ' }],
  ['a wrong chat and a wrong web address: the chat is named first', { ...token, PINLER_ALERT_TELEGRAM_CHAT_ID: 'x', PINLER_PUBLIC_URL: 'ftp://x.example' }],
  ...originStarts.map(([name, settings]) => [name, { ...token, ...chat, ...settings }]),
];

const starts = { email: emailStarts, slack: slackStarts, telegram: telegramStarts };

// A start case loads the module with these settings alone, and when it loads, delivers one failed check.
async function startCase(tools, channel, settings) {
  if (channel === 'email') return deliverByMail(tools.oldPath, settings, failedEvent);
  const answers = [channels[channel].accepted];
  return deliverOverWeb(tools.oldPath, channels[channel].folder, settings, failedEvent, { answers });
}

const slackLimited = (seconds) => ({ status: 429, body: 'rate_limited', headers: seconds === undefined ? {} : { 'retry-after': seconds } });
const telegramLimited = (seconds) => ({
  status: 429,
  json: { ok: false, error_code: 429, description: 'Too Many Requests: retry after ' + seconds + ' for bot' + madeUp.token,
    parameters: seconds === undefined ? {} : { retry_after: seconds } },
});
const slackOk = channels.slack.accepted;
const telegramOk = channels.telegram.accepted;

const slackFailures = [
  ['accepted with 200', { answers: [slackOk] }],
  ['accepted with 204 and no body', { answers: [{ status: 204 }] }],
  ['accepted with 201 and any body', { answers: [{ status: 201, body: 'Created' }] }],
  ['refused with a reason of small letters', { answers: [{ status: 404, body: 'channel_not_found' }] }],
  ['refused with a reason in spaces and a line end', { answers: [{ status: 400, body: '  invalid_payload \n' }] }],
  ['refused with a reason of 64 letters', { answers: [{ status: 400, body: 'a'.repeat(64) }] }],
  ['refused with a reason of 65 letters', { answers: [{ status: 400, body: 'a'.repeat(65) }] }],
  ['refused with a reason in capitals', { answers: [{ status: 400, body: 'Invalid_Token' }] }],
  ['refused with a reason with a digit', { answers: [{ status: 400, body: 'error_42' }] }],
  ['refused with a reason that is not Latin', { answers: [{ status: 400, body: 'ошибка' }] }],
  ['refused with a reason with an accented letter', { answers: [{ status: 400, body: 'invalid_tokén' }] }],
  ['refused with a sentence that holds the address', { answers: [{ status: 403, body: 'no such hook ' + madeUp.webhook }] }],
  ['refused with an empty body', { answers: [{ status: 500 }] }],
  ['rate limited, 0 seconds, then accepted', { answers: [slackLimited('0'), slackOk] }],
  ['rate limited, 1 second, then accepted', { answers: [slackLimited('1'), slackOk] }],
  ['rate limited, 3 seconds, then accepted', { answers: [slackLimited('3'), slackOk] }],
  ['rate limited, 4 seconds', { answers: [slackLimited('4'), slackOk] }],
  ['rate limited, 30 seconds', { answers: [slackLimited('30')] }],
  ['rate limited without a time', { answers: [slackLimited(undefined)] }],
  ['rate limited, a time with a fraction', { answers: [slackLimited('1.5')] }],
  ['rate limited, a time in words', { answers: [slackLimited('soon')] }],
  ['rate limited, a time as a date', { answers: [slackLimited('Wed, 21 Oct 2026 07:28:00 GMT')] }],
  ['rate limited, a time of six digits', { answers: [slackLimited('999999')] }],
  ['rate limited, a time of seven digits', { answers: [slackLimited('1234567')] }],
  ['rate limited, a time with a leading zero', { answers: [slackLimited('02'), slackOk] }],
  ['rate limited, a negative time', { answers: [slackLimited('-1')] }],
  ['rate limited twice', { answers: [slackLimited('1'), slackLimited('2')] }],
  ['rate limited, then refused', { answers: [slackLimited('1'), { status: 500, body: 'internal_error' }] }],
  ['429 with a short time and another status first', { answers: [{ status: 503, headers: { 'retry-after': '1' } }] }],
  ['not reached, the reason names a code', { answers: [{ fails: { code: 'ENOTFOUND' } }] }],
  ['not reached, the code on the error itself', { answers: [{ fails: { code: 'ECONNRESET', on: 'error' } }] }],
  ['not reached, a code of the fetch library', { answers: [{ fails: { code: 'UND_ERR_CONNECT_TIMEOUT' } }] }],
  ['not reached, a code in small letters', { answers: [{ fails: { code: 'econnreset' } }] }],
  ['not reached, a code of one letter', { answers: [{ fails: { code: 'E' } }] }],
  ['not reached, a code of 42 letters', { answers: [{ fails: { code: 'E' + 'X'.repeat(41) } }] }],
  ['not reached, a code that is a number', { answers: [{ fails: { code: 42 } }] }],
  ['not reached, no code', { answers: [{ fails: {} }] }],
  ['stopped before it starts', { abort: 'before', answers: [slackOk] }],
  ['stopped before it starts, with a malformed event: the event is named first', { abort: 'before', answers: [slackOk],
    event: { ...rankEvent, currentPosition: 0 } }],
  ['stopped during the request', { abort: 'during the first request', answers: [slackOk] }],
  ['stopped while waiting out a rate limit', { abort: 'during the wait', answers: [slackLimited('3'), slackOk] }],
  ['stopped after the server accepted it', { answers: [{ ...slackOk, abortAfter: true }] }],
];

const telegramFailures = [
  ['accepted', { answers: [telegramOk] }],
  ['HTTP 200 and ok false', { answers: [{ json: { ok: false, description: 'Bad Request: chat not found' } }] }],
  ['HTTP 200 and ok as text', { answers: [{ json: { ok: 'true' } }] }],
  ['HTTP 200 and no JSON', { answers: [{ status: 200, body: 'ok' }] }],
  ['HTTP 500 and ok true', { answers: [{ status: 500, json: { ok: true } }] }],
  ['refused, the reason holds the token', { answers: [{ status: 401, json: { ok: false, error_code: 401,
    description: 'Unauthorized for bot' + madeUp.token } }] }],
  ['refused, the reason holds the token twice', { answers: [{ status: 400, json: { ok: false,
    description: madeUp.token + ' and ' + madeUp.token } }] }],
  ['refused, the reason holds control characters', { answers: [{ status: 400, json: { ok: false,
    description: 'Bad\nRequest:\tchat\u0000not\u007ffound\r' } }] }],
  ['refused, a reason of 200 characters', { answers: [{ status: 400, json: { ok: false, description: 'r'.repeat(200) } }] }],
  ['refused, a reason of 201 characters', { answers: [{ status: 400, json: { ok: false, description: 'r'.repeat(201) } }] }],
  ['refused, a reason of 250 characters', { answers: [{ status: 400, json: { ok: false, description: 'r'.repeat(250) } }] }],
  ['refused, a reason of 201 letters of two bytes each', { answers: [{ status: 400, json: { ok: false, description: 'ж'.repeat(201) } }] }],
  ['refused, a reason that is not Latin', { answers: [{ status: 400, json: { ok: false, description: 'Ошибка: чат не найден' } }] }],
  ['refused, a reason cut inside a pair of a letter outside the first plane', { answers: [{ status: 400, json: { ok: false,
    description: 'r'.repeat(199) + '\u{1D538}\u{1D539}' } }] }],
  ['refused, a reason that is a number', { answers: [{ status: 400, json: { ok: false, description: 42 } }] }],
  ['refused without JSON', { answers: [{ status: 502, body: '<html>Bad Gateway</html>' }] }],
  ['rate limited, 0 seconds, then accepted', { answers: [telegramLimited(0), telegramOk] }],
  ['rate limited, 1 second, then accepted', { answers: [telegramLimited(1), telegramOk] }],
  ['rate limited, 3 seconds, then accepted', { answers: [telegramLimited(3), telegramOk] }],
  ['rate limited, 4 seconds', { answers: [telegramLimited(4), telegramOk] }],
  ['rate limited, 30 seconds', { answers: [telegramLimited(30)] }],
  ['rate limited without a time', { answers: [telegramLimited(undefined)] }],
  ['rate limited, a negative time', { answers: [telegramLimited(-1)] }],
  ['rate limited, a time with a fraction', { answers: [telegramLimited(1.5)] }],
  ['rate limited, a time as text', { answers: [telegramLimited('1')] }],
  ['rate limited twice', { answers: [telegramLimited(1), telegramLimited(2)] }],
  ['rate limited, then refused', { answers: [telegramLimited(1), { status: 400, json: { ok: false, description: 'Bad Request' } }] }],
  ['retry_after with another status', { answers: [{ status: 400, json: { ok: false, parameters: { retry_after: 1 } } }] }],
  ['not reached, the reason names a code', { answers: [{ fails: { code: 'ECONNREFUSED' } }] }],
  ['not reached, the code on the error itself', { answers: [{ fails: { code: 'ETIMEDOUT', on: 'error' } }] }],
  ['not reached, a code in small letters', { answers: [{ fails: { code: 'econnrefused' } }] }],
  ['not reached, no code', { answers: [{ fails: {} }] }],
  ['stopped before it starts', { abort: 'before', answers: [telegramOk] }],
  ['stopped before it starts, with a malformed event: the event is named first', { abort: 'before', answers: [telegramOk],
    event: { ...rankEvent, version: 2 } }],
  ['stopped during the request', { abort: 'during the first request', answers: [telegramOk] }],
  ['stopped while waiting out a rate limit', { abort: 'during the wait', answers: [telegramLimited(3), telegramOk] }],
  ['stopped after the server accepted it', { answers: [{ ...telegramOk, abortAfter: true }] }],
];

const emailFailures = [
  ['accepted', {}],
  ['refused with a code and an answer number', { refuse: { code: 'EAUTH', responseCode: 535,
    message: 'Invalid login: 535 rejected for smtp://alerts:made-up@mail.example.com' } }],
  ['refused with a code alone', { refuse: { code: 'ECONNECTION' } }],
  ['refused with an answer number alone', { refuse: { responseCode: 550 } }],
  ['refused with an answer number that is a fraction', { refuse: { code: 'EENVELOPE', responseCode: 550.5 } }],
  ['refused with an answer number as text', { refuse: { code: 'EMESSAGE', responseCode: '421' } }],
  ['refused with a code in small letters', { refuse: { code: 'eauth' } }],
  ['refused with a code of two letters', { refuse: { code: 'EA' } }],
  ['refused with a code of 21 letters', { refuse: { code: 'E' + 'A'.repeat(20) } }],
  ['refused with a code of 22 letters', { refuse: { code: 'E' + 'A'.repeat(21) } }],
  ['refused with a code that does not start with E', { refuse: { code: 'AUTH' } }],
  ['refused with a code with an accented letter', { refuse: { code: 'EÄUTH' } }],
  ['refused with nothing to name', { refuse: { message: '550 mailbox unavailable at mail.example.com' } }],
  ['stopped before it starts', { abort: 'before' }],
  ['stopped before it starts, with a malformed event: the event is named first', { abort: 'before',
    event: { ...rankEvent, id: 'not-a-uuid' } }],
  ['stopped while sending', { abort: 'while sending' }],
  ['stopped after the server accepted it', { abort: 'after sending' }],
];

const failures = { email: emailFailures, slack: slackFailures, telegram: telegramFailures };

async function failureCase(tools, channel, script) {
  const settings = { ...channels[channel].settings, ...app };
  const event = script.event ?? rankEvent;
  if (channel === 'email') return deliverByMail(tools.oldPath, settings, event, script);
  return deliverOverWeb(tools.oldPath, channels[channel].folder, settings, event, script);
}

const moment = '2026-08-03T12:00:05.000Z';

export async function channelCaseFiles(tools) {
  const counts = {};
  for (const channel of Object.keys(channels)) {
    const from = [channels[channel].from];
    const started = [];
    for (const [name, settings] of starts[channel]) {
      const output = await tools.during({ moment }, () => startCase(tools, channel, settings));
      started.push({ name, input: [settings], output });
    }
    tools.file(channel + '-start.json', caseFile(from, ['Each case loads the module with these settings and no other one.',
      '`output.start` is the sentence that stopped the start; otherwise the module delivered one failed check: what it sent.'],
    started));
    const ended = [];
    for (const [name, script] of failures[channel]) {
      const output = await tools.during({ moment }, () => failureCase(tools, channel, script));
      ended.push({ name, input: [script], output });
    }
    tools.file(channel + '-failures.json', caseFile(from, ['Each case delivers a rank change with an earlier run (or the event',
      'the case names) with the settings of the channel and PINLER_PUBLIC_URL. `answers` are what the stand-in answered, in order;',
      '`waits` the milliseconds the module asked to wait; `abort` when the deadline of the delivery came.'], ended));
    counts[channel + '-start'] = started.length;
    counts[channel + '-failures'] = ended.length;
  }
  return counts;
}
