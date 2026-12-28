// SPDX-License-Identifier: Apache-2.0
// What the old alert channels reach outside, answered here: the settings, the web, the mail transport, the wait of a rate
// limit, the disk and the random names. Nothing leaves this process. The old modules are run as they are; only the
// built-in functions they import are swapped for the time of one case and put back after it.
import { createRequire, syncBuiltinESMExports } from 'node:module';
import { pathToFileURL } from 'node:url';

const require = createRequire(import.meta.url);

// Every setting the alert area reads. A case starts from none of them and sets only its own.
export const alertSettings = [
  'PINLER_ALERT_SINK_MODULES', 'PINLER_ALERT_SINK_GRANTS', 'PINLER_ALERT_FILE_DIR',
  'PINLER_ALERT_EMAIL_SMTP_URL', 'PINLER_ALERT_EMAIL_FROM', 'PINLER_ALERT_EMAIL_TO',
  'PINLER_AUTH_SMTP_URL', 'PINLER_AUTH_EMAIL_FROM', 'PINLER_PUBLIC_URL', 'PINLER_AUTH_URL',
  'PINLER_ALERT_SLACK_WEBHOOK_URL', 'PINLER_ALERT_TELEGRAM_BOT_TOKEN', 'PINLER_ALERT_TELEGRAM_CHAT_ID',
];

export async function withSettings(settings, act) {
  const kept = alertSettings.map((name) => [name, process.env[name]]);
  for (const name of alertSettings) delete process.env[name];
  Object.assign(process.env, settings);
  try {
    return await act();
  } finally {
    for (const [name, value] of kept) {
      if (value === undefined) delete process.env[name];
      else process.env[name] = value;
    }
  }
}

// Swaps exported functions of built-in modules (`{ 'node:crypto': { randomUUID } }`), also for modules that imported them
// by name, and puts the old ones back afterwards.
export async function withBuiltins(swaps, act) {
  const kept = [];
  for (const [name, values] of Object.entries(swaps)) {
    const target = require(name);
    for (const [key, value] of Object.entries(values)) {
      kept.push([target, key, target[key]]);
      target[key] = value;
    }
  }
  syncBuiltinESMExports();
  try {
    return await act();
  } finally {
    for (const [target, key, value] of kept.reverse()) target[key] = value;
    syncBuiltinESMExports();
  }
}

const loopback = new Set(['127.0.0.1', '::1', 'localhost']);

function refuseOutside(host) {
  if (!loopback.has(String(host))) throw new Error('The golden files of alerts reach no outside host, and ' + host + ' was asked.');
}

function hostOf(values) {
  const [first, second] = values;
  if (typeof first === 'object' && first !== null) return first.host ?? first.hostname ?? 'localhost';
  if (typeof first === 'number') return typeof second === 'string' ? second : 'localhost';
  return first;
}

// Name lookups and connections to anything but this machine fail, for the whole run of the generator.
export async function onlyThisMachine(act) {
  const net = require('node:net');
  const tls = require('node:tls');
  const dns = require('node:dns');
  const guard = (real, pick) => function guarded(...values) {
    refuseOutside(pick(values));
    return real.apply(this, values);
  };
  const lookups = ['resolve', 'resolve4', 'resolve6', 'resolveMx', 'resolveTxt', 'resolveAny', 'resolveCname'];
  const swaps = {
    'node:net': { connect: guard(net.connect, hostOf), createConnection: guard(net.createConnection, hostOf) },
    'node:tls': { connect: guard(tls.connect, hostOf) },
    'node:dns': { lookup: guard(dns.lookup, (values) => values[0]) },
    'node:dns/promises': { lookup: guard(dns.promises.lookup, (values) => values[0]) },
  };
  for (const name of lookups) {
    swaps['node:dns'][name] = guard(dns[name], (values) => values[0]);
    swaps['node:dns/promises'][name] = guard(dns.promises[name], (values) => values[0]);
  }
  return withBuiltins(swaps, act);
}

let loads = 0;

// A channel module read anew, so its settings are read again as at the start of a server.
export async function loadChannel(oldPath, folder, settings) {
  const url = pathToFileURL(oldPath('packages/plugins/' + folder + '/index.mjs'));
  loads += 1;
  url.searchParams.set('golden-load', String(loads));
  return withSettings(settings, async () => (await import(url.href)).default);
}

export function sinkFacts(sink) {
  return { version: sink.version, capability: sink.capability, id: sink.id, name: sink.name };
}

// The waits a channel asks for, answered at once. `abortOnWait` stops the delivery while it waits, as a deadline would.
export function waitStandIn(record, abortOnWait) {
  return async function wait(milliseconds, value, options) {
    record.push(milliseconds);
    const signal = options?.signal;
    if (abortOnWait) abortOnWait();
    if (signal?.aborted) {
      throw Object.assign(new Error('The operation was aborted'), { name: 'AbortError', cause: signal.reason });
    }
    return value;
  };
}

// An answer of the stand-in web: `{ status, body, headers }`, `{ json, status }`, or `{ fails: { code, on } }` for a request
// that never reached the server.
function responseOf(answer, url) {
  if (answer.fails) {
    const { code, on = 'cause' } = answer.fails;
    const reason = Object.assign(new Error('connection failed for ' + url), code === undefined ? {} : { code });
    if (on === 'error') throw reason;
    throw new TypeError('fetch failed for ' + url, { cause: reason });
  }
  if (answer.json !== undefined) return Response.json(answer.json, { status: answer.status ?? 200, headers: answer.headers });
  return new Response(answer.body ?? null, { status: answer.status ?? 200, headers: answer.headers });
}

// The web for one delivery: answers in order, the last one again when the list runs out. `abortOn` names the request
// (1 or 2) during which the delivery is stopped, before its answer comes.
export function webStandIn(answers, { signal, abort, abortOn } = {}) {
  const requests = [];
  async function fetch(url, init = {}) {
    const request = { url: String(url), method: init.method, headers: init.headers, body: init.body };
    request.signal = init.signal === signal ? 'the signal of the delivery' : 'another signal';
    requests.push(request);
    if (abortOn === requests.length) {
      abort();
      throw init.signal.reason;
    }
    const answer = answers[Math.min(requests.length, answers.length) - 1];
    if (answer.abortAfter) abort();
    return responseOf(answer, url);
  }
  return { fetch, requests };
}

// A text with half of a character pair cannot be written as UTF-8; the half is written as a mark that names it.
export function wholeText(text) {
  return text.replace(/[\ud800-\udfff]/g, (half, at) => {
    const pairs = /[\ud800-\udbff]/.test(half) ? /[\udc00-\udfff]/.test(text[at + 1] ?? '') : /[\ud800-\udbff]/.test(text[at - 1] ?? '');
    if (pairs) return half;
    return '<half of a pair: U+' + half.charCodeAt(0).toString(16).toUpperCase() + '>';
  });
}
