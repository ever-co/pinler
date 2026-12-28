// SPDX-License-Identifier: Apache-2.0
// Runs the old API inside the generator's own process and writes down what it answers, step by step.
//
// The old server starts on its built files (`apps/api/dist`) with an embedded database in memory, made-up settings and the
// mail box of its own test fixtures. Its clock stands still once it has started, and moves only when a step says so, so every
// time it answers is the same in each run; the embedded database reads the same clock. What the old code makes at random
// (ids, tokens, keys, cookies, digests) becomes a numbered mark in the order it first appears in an answer or a mail. A person's
// id, own workspace and session get the person's name. What the generator typed stays as it is.
/** The signing secret of the old sign-in, made up; a generator signs with it what a mail would carry. */
export const authSecret = 'g25-made-up-auth-secret-000000000000000000';
export const webOrigin = 'http://localhost:4311';
// The old server starts an hour before the first step, on a clock that runs; its timers then count from the same day.
const bootMoment = '2026-03-02T08:00:00.000Z';
export const firstMoment = '2026-03-02T09:00:00.000Z';
const relaySecret = 'g25-made-up-relay-secret-0000000000000000';
const answerHeaders = ['cache-control', 'content-type', 'location', 'referrer-policy', 'retry-after', 'set-cookie',
  'www-authenticate'];
const sessionCookie = 'pinler-id.session_token';
const second = 1000;

const patterns = {
  // A signed token is one value: its first part is the same in every token and would otherwise come back from file to file.
  signed: /(?<![0-9a-zA-Z_-])eyJ[0-9a-zA-Z_-]+\.[0-9a-zA-Z_-]+\.[0-9a-zA-Z_-]+/,
  id:/\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b/,
  hash: /(?<![0-9a-zA-Z])[0-9a-f]{32,}(?![0-9a-zA-Z])/,
  // A prefix the old code puts before a secret (`pnl_`) says what the secret is for, so it stays readable. Only the prefixes
  // of the old code are kept: a random token may start with a few small letters and a `_` too.
  token: /(?<=(?<![0-9a-zA-Z_-])(?:pnl_|pinv_|plb_|pshr_|pssr_|whsec_)?)(?!(?:pnl_|pinv_|plb_|pshr_|pssr_|whsec_)[0-9a-zA-Z_-]{16})(?=[0-9A-Z_-]*[a-z])(?=[0-9a-z_-]*[A-Z])[0-9a-zA-Z_-]{20,}(?![0-9a-zA-Z_-])/,
};
const kinds = Object.keys(patterns);
const anyKind = new RegExp(kinds.map((kind) => '(?<' + kind + '>' + patterns[kind].source + ')').join('|'), 'g');
const cookieContent = /^[^=]+=([^;]{16,})/;

/** A clock for the old code: it runs from `bootMoment` while the server starts, then stands still at each `set`. */
function installClock() {
  const RealDate = globalThis.Date;
  const runningFrom = RealDate.parse(bootMoment) - performance.now();
  let fixed;
  const now = () => fixed ?? Math.floor(runningFrom + performance.now());
  class ClockDate extends RealDate {
    constructor(...values) {
      super(...(values.length ? values : [now()]));
    }

    static now() {
      return now();
    }
  }
  globalThis.Date = ClockDate;
  return {
    set: (moment) => {
      fixed = RealDate.parse(moment);
    },
    advance: (milliseconds) => {
      fixed += milliseconds;
    },
    moment: () => new RealDate(fixed).toISOString(),
    restore: () => {
      globalThis.Date = RealDate;
    },
  };
}

/** Values the old code made at random, each with the mark that stands for it in the files. */
function markBook() {
  const marks = new Map();
  const named = new Set();
  const counts = new Map();
  const typed = new Set();
  const retired = new Set();

  function numbered(kind, value) {
    const isKnown = marks.has(value) || typed.has(value);
    if (isKnown) return;
    // The old code shows again a value of an earlier file, or makes the same one again (a cookie signed with the secret):
    // in this file it is new, so it gets a number of this file.
    retired.delete(value);
    const count = (counts.get(kind) ?? 0) + 1;
    counts.set(kind, count);
    marks.set(value, '<' + kind + ':' + count + '>');
  }

  function found(text) {
    const values = [];
    for (const match of text.matchAll(anyKind)) {
      const kind = kinds.find((name) => match.groups[name] !== undefined);
      values.push({ kind, value: match[0] });
    }
    return values;
  }

  return {
    name: (value, mark) => {
      marks.set(value, '<' + mark + '>');
      named.add(value);
    },
    // A value first seen in what the generator sent was typed by it.
    typed(text) {
      for (const { value } of found(text)) {
        if (retired.has(value)) throw new Error('A value of an earlier file comes back: give it a name with `name`.');
        if (!marks.has(value)) typed.add(value);
      }
    },
    // Each file counts its marks from 1. Only named values go from one file to the next.
    nextFile() {
      for (const value of marks.keys()) {
        if (named.has(value)) continue;
        retired.add(value);
        marks.delete(value);
      }
      counts.clear();
    },
    // A value first seen in what the old code wrote was made by it.
    made(text) {
      for (const { kind, value } of found(text)) numbered(kind, value);
    },
    madeCookie(cookie) {
      const content = cookieContent.exec(cookie)?.[1];
      if (content) numbered('cookie', content);
    },
    apply(text) {
      const values = [...marks.keys()].sort((left, right) => right.length - left.length);
      return values.reduce((result, value) => result.replaceAll(value, marks.get(value)), text);
    },
  };
}

function withSettings(settings) {
  const saved = {};
  for (const [name, value] of Object.entries(settings)) {
    saved[name] = process.env[name];
    if (value === undefined) delete process.env[name];
    else process.env[name] = value;
  }
  return () => {
    for (const [name, value] of Object.entries(saved)) {
      if (value === undefined) delete process.env[name];
      else process.env[name] = value;
    }
  };
}

function bodyOf(text, type) {
  if (!text) return undefined;
  if (!/json/.test(type ?? '')) return { text };
  try {
    return { json: JSON.parse(text) };
  } catch {
    return { text };
  }
}

function picked(headers) {
  const kept = {};
  for (const name of answerHeaders) {
    if (name === 'set-cookie') {
      const cookies = headers.getSetCookie();
      if (cookies.length) kept[name] = cookies.map((value) => value.replace(/(Expires)=[^;]+/i, '$1=<date>'));
    } else if (headers.has(name)) {
      kept[name] = headers.get(name);
    }
  }
  return kept;
}

// A browser keeps a cookie until its time runs out; one with no value or no time left is gone at once.
function keep(jar, setCookie, now) {
  const [pair, ...attributes] = setCookie.split(';');
  const at = pair.indexOf('=');
  const key = pair.slice(0, at).trim();
  const value = pair.slice(at + 1).trim();
  let until;
  for (const attribute of attributes) {
    const [name, setting = ''] = attribute.split('=').map((part) => part.trim());
    if (/^max-age$/i.test(name)) until = now + Number(setting) * second;
    else if (/^expires$/i.test(name) && until === undefined) until = Date.parse(setting);
  }
  const ended = until !== undefined && until <= now;
  if (!value || ended) jar.delete(key);
  else jar.set(key, { value, until });
}

function stillKept(jar, now) {
  for (const [key, { until }] of jar) if (until !== undefined && until <= now) jar.delete(key);
  return jar;
}

/** The parts of a mail a person reads: who sent it, to whom, its subject and its text. */
function mailOf(raw) {
  const lines = raw.split('\n').map((line) => (line.startsWith('..') ? line.slice(1) : line));
  const [head, ...rest] = lines.join('\n').split('\n\n');
  const fields = {};
  for (const line of head.replace(/\n[ \t]+/g, ' ').split('\n')) {
    const at = line.indexOf(':');
    fields[line.slice(0, at).toLowerCase()] = line.slice(at + 1).trim();
  }
  const encoded = rest.join('\n\n');
  const quoted = /quoted-printable/i.test(fields['content-transfer-encoding'] ?? '');
  const softBreaks = quoted ? encoded.replace(/=\n/g, '') : encoded;
  const bytes = quoted ? softBreaks.replace(/=([\da-f]{2})/gi, (_, hex) => String.fromCharCode(parseInt(hex, 16))) : softBreaks;
  const text = Buffer.from(bytes, 'latin1').toString('utf8');
  return { from: fields.from, to: fields.to, subject: fields.subject, 'content-type': fields['content-type'], text };
}

/**
 * Starts the old API with `settings` on top of the usual ones; a setting given as `undefined` is left out. `tools` are those the
 * frame gives a generator. `names` gives values the generator knows before the old server starts, an address of a stand-in
 * for example, a mark of their own: `{ [value]: 'issuer' }`.
 */
export async function oldApi(tools, { settings = {}, names = {} } = {}) {
  const clock = installClock();
  const book = markBook();
  for (const [value, mark] of Object.entries(names)) book.name(value, mark);
  const common = tools.oldPackage('apps/api', '@nestjs/common');
  common.Logger.overrideLogger(false);
  const { testMailbox } = await tools.old('apps/api/test/fixtures/account-identity.mjs');
  const mailbox = await testMailbox();
  const shown = { NODE_ENV: 'test', PINLER_DATA_DIR: 'memory://', PINLER_AUTH_URL: webOrigin,
    PINLER_AUTH_SECRET: authSecret, PINLER_AUTH_SMTP_URL: '<mail box>',
    PINLER_AUTH_EMAIL_FROM: 'Pinler <local@example.test>', ...settings };
  const mailServer = shown.PINLER_AUTH_SMTP_URL === undefined ? undefined : mailbox.url;
  const restoreSettings = withSettings({ DATABASE_URL: undefined, PINLER_DB_DRIVER: undefined, PINLER_AUTH_WORKSPACE_BINDINGS: undefined,
    PINLER_API_KEYS: undefined, ...shown, PINLER_AUTH_SMTP_URL: mailServer, PINLER_AUTH_RELAY_SECRET: relaySecret });
  const origin = shown.PINLER_AUTH_URL ?? webOrigin;
  const { createApp } = await tools.old('apps/api/dist/app.js');
  const app = await createApp();
  await app.listen(0, '127.0.0.1');
  const api = await app.getUrl();
  clock.set(firstMoment);
  const steps = [];
  const people = {};
  const sessions = new Map();
  let signedIn = 0;
  let mailsRead = 0;

  // Mails of a step are written down; those of signing a person in before the steps are not.
  function readMails({ written }) {
    const fresh = mailbox.messages.slice(mailsRead).map(mailOf);
    mailsRead = mailbox.messages.length;
    if (written) for (const mail of fresh) book.made(mail.text);
    return fresh;
  }

  async function send({ method = 'GET', path, headers = {}, body, raw, network = '192.0.2.1' }) {
    clock.advance(second);
    const sent = { origin, ...headers };
    const payload = raw ?? (body === undefined ? undefined : JSON.stringify(body));
    if (payload !== undefined && !Object.hasOwn(headers, 'content-type')) sent['content-type'] = 'application/json';
    for (const [name, value] of Object.entries(sent)) if (value === undefined) delete sent[name];
    const relay = { 'x-pinler-client-ip': network, 'x-pinler-auth-relay': relaySecret };
    const response = await fetch(api + path, { method, redirect: 'manual', headers: { ...sent, ...relay }, body: payload });
    const text = await response.text();
    return { sent, payload, response, text };
  }

  async function signInByMail(person, network) {
    await send({ method: 'POST', path: '/api/auth/sign-in/magic-link', body: { email: person.email, callbackURL: '/' }, network });
    const link = new URL(readMails({ written: false }).at(-1).text.match(/https?:\/\/\S+/)[0]);
    const opened = await send({ path: link.pathname + link.search, network });
    return { at: clock.moment(), cookie: opened.response.headers.getSetCookie().find((value) => value.startsWith(sessionCookie + '=')) };
  }

  async function signUpWithPassword(person, network) {
    const body = { name: person.name, email: person.email, password: person.password, callbackURL: '/' };
    await send({ method: 'POST', path: '/api/auth/sign-up/email', body, network });
    const link = new URL(readMails({ written: false }).at(-1).text.match(/https?:\/\/\S+/)[0]);
    const opened = await send({ path: link.pathname + link.search, network });
    return { at: clock.moment(), cookie: opened.response.headers.getSetCookie().find((value) => value.startsWith(sessionCookie + '=')) };
  }

  return {
    clock,
    app,
    old: tools.old,

    /** Signs a made-up person in by a mail link, or signs them up with a password and opens the link of the proof. */
    async person(alias, { email, name, password, network = '198.51.100.' + (signedIn + 1) }) {
      signedIn += 1;
      const person = { email, name, password };
      const opened = password ? await signUpWithPassword(person, network) : await signInByMail(person, network);
      const cookie = opened.cookie.split(';')[0];
      const session = cookie.slice(cookie.indexOf('=') + 1);
      const answer = await send({ path: '/v1/auth/session', headers: { authorization: 'PinlerSession ' + session }, network });
      const { userId, tenant } = JSON.parse(answer.text);
      book.name(session, 'session:' + alias);
      book.name(userId, 'person:' + alias);
      const by = password ? 'password, address proven by the link of its mail' : 'mail link';
      people[alias] = { email, ...(name && { name }), by, sessionAt: opened.at, network };
      return { alias, email, userId, tenant, cookie, session, authorization: 'PinlerSession ' + session, network, sessionAt: opened.at };
    },

    /** Signs a person in once more by a mail link, after their session ended for example, and writes down that it happened. */
    async again(person) {
      const count = (sessions.get(person.alias) ?? 1) + 1;
      sessions.set(person.alias, count);
      const opened = await signInByMail(person, person.network);
      const cookie = opened.cookie.split(';')[0];
      const session = cookie.slice(cookie.indexOf('=') + 1);
      book.name(session, 'session:' + person.alias + ':' + count);
      steps.push({ signIn: person.alias, by: 'mail link', session, at: opened.at });
      return { ...person, cookie, session, authorization: 'PinlerSession ' + session, sessionAt: opened.at };
    },

    /** A browser on one network that keeps the cookies the old server sets and sends them back. */
    browser(network) {
      const jar = new Map();
      const now = () => Date.parse(clock.moment()) + second;
      const step = async (name, request) => {
        const cookie = [...stillKept(jar, now())].map(([key, { value }]) => key + '=' + value).join('; ');
        const headers = { ...(cookie && { cookie }), ...request.headers };
        const answer = await this.step(name, { ...request, headers, network });
        for (const value of answer.headers.getSetCookie()) keep(jar, value, now() - second);
        return answer;
      };
      // The value of a cookie by the end of its name, so `__Secure-` in front changes nothing.
      const cookie = (ending) => [...jar].find(([key]) => key.endsWith(ending))?.[1].value;
      return { step, network, cookie };
    },

    /** The mail server stops answering. */
    async stopMail() {
      await mailbox.close();
    },

    /** Moves the clock: `later(15 * 60_000)`. */
    later(milliseconds) {
      clock.advance(milliseconds);
    },

    /** The next step happens at `moment`. */
    nextAt(moment) {
      clock.set(moment);
      clock.advance(-second);
    },

    /** Changes something in the old server that no request can, the way its own tests do, and writes down what changed. */
    async change(what, act) {
      clock.advance(second);
      await act();
      steps.push({ change: what, at: clock.moment() });
    },

    /** Writes a line the old code filled (rows read from its database), with what it made at random marked. */
    record(line) {
      book.made(JSON.stringify(line));
      steps.push(line);
    },

    /** Gives a value a mark with a name of its own, for a value the generator made known before the old code shows it. */
    name: book.name,

    /**
     * Sends one request, writes it down under `name` with the old answer, and gives the answer back. `shown` is the body
     * written in place of the one sent, for a value the generator worked out from a random one (a proof of work).
     */
    async step(name, request) {
      const { sent, payload, response, text } = await send(request);
      const [path, query] = request.path.split('?');
      const written = { method: request.method ?? 'GET', path, ...(query && { query }), headers: sent };
      const sentBody = request.shown ? { json: request.shown } : bodyOf(payload, sent['content-type']);
      if (sentBody) written.body = sentBody;
      book.typed(JSON.stringify(written));
      const headers = picked(response.headers);
      for (const cookie of headers['set-cookie'] ?? []) book.madeCookie(cookie);
      const answer = { status: response.status, headers };
      const got = bodyOf(text, headers['content-type']);
      if (got) answer.body = got;
      book.made(JSON.stringify({ ...answer, headers: { ...headers, 'set-cookie': undefined } }));
      const mails = readMails({ written: true });
      const line = { case: name, at: clock.moment(), ...(request.network && { network: request.network }), request: written, answer };
      if (mails.length) line.mails = mails;
      steps.push(line);
      return { status: response.status, headers: response.headers, json: got?.json, text, mails };
    },

    /** The text of a golden file with every step since the last one. `from` names the old files it holds the answers of. */
    file({ from, ...extra }) {
      const head = { from, settings: shown, ...extra, people: { ...people } };
      const lines = steps.splice(0).map((line) => book.apply(JSON.stringify(line)));
      const opening = Object.entries(head).map(([key, value]) => JSON.stringify(key) + ': ' + book.apply(JSON.stringify(value))).join(',\n');
      book.nextFile();
      for (const alias of Object.keys(people)) delete people[alias];
      sessions.clear();
      return '{\n' + opening + ',\n"steps": [\n' + lines.join(',\n') + '\n]\n}\n';
    },

    async close() {
      try {
        await app.close();
        await mailbox.close();
      } finally {
        restoreSettings();
        clock.restore();
      }
    },
  };
}
