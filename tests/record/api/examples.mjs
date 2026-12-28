// SPDX-License-Identifier: Apache-2.0
// Turns two recordings of one old test file into the examples kept in tests/golden/api.
import { createHash } from 'node:crypto';
import { look, markBook, partners } from './marks.mjs';

const decode = (text) => Buffer.from(text ?? '', 'base64');
const readable = /json|text|xml|svg|javascript|csv|urlencoded/;

function settingNames(first, second) {
  const names = [];
  for (const [name, value] of Object.entries(first)) {
    const other = second[name] ?? '';
    if (name === 'PINLER_API_KEYS') {
      const otherKeys = JSON.parse(other || '{}');
      for (const [workspace, key] of Object.entries(JSON.parse(value))) {
        names.push({ name: 'key:' + workspace, first: key, second: otherKeys[workspace] ?? '' });
      }
    } else if (/SECRET|TOKEN|PASSWORD/.test(name) && value.length >= 16) {
      names.push({ name: 'setting:' + name, first: value, second: other });
    }
  }
  return names;
}

function content(bytes, type) {
  if (!bytes.length) return undefined;
  if (!readable.test(type ?? '')) return { bytes: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex') };
  const text = bytes.toString('utf8');
  if (!/json/.test(type)) return { text };
  try {
    return { json: JSON.parse(text) };
  } catch {
    return { text };
  }
}

const filled = (values) => Object.fromEntries(Object.entries(values ?? {}).filter(([, value]) => value !== ''));

// One exchange in the shape it is kept in, with the values of its own recording.
function exchange(line) {
  const [path, query] = line.url.split('?');
  const { 'set-cookie': cookies, ...answerHeaders } = filled(line.answerHeaders);
  const { cookie, ...requestHeaders } = filled(line.headers);
  const sent = content(decode(line.body), requestHeaders['content-type']);
  const got = content(decode(line.answer), answerHeaders['content-type']);
  return {
    test: line.test,
    server: line.server,
    cookie,
    cookies: cookies && [cookies].flat().map((value) => value.replace(/(Expires)=[^;]+/, '$1=<date>')),
    request: { method: line.method, path, ...(query && { query }), headers: requestHeaders, ...(sent && { body: sent }) },
    answer: { status: line.status ?? null, headers: answerHeaders, ...(got && { body: got }), ...(!line.finished && { cutOff: true }) },
  };
}

const groups = (lines) => Map.groupBy(lines.filter(({ method }) => method), ({ server, test }) => server + ' ' + test);

// A test that waits for a result asks the same again and again. Answers that look the same are kept once.
function withoutRepeats(exchanges, isWritten) {
  let seen = new Set();
  return exchanges.filter(({ request, answer, cookie }) => {
    if (request.method !== 'GET') {
      seen = new Set();
      return true;
    }
    const key = JSON.stringify([request, cookie, look(answer, isWritten)]);
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

const address = ({ request }) => request.path + (request.query ? '?' + request.query : '');

// The names and lists an answer has, without its values: a time can be missing until a run starts.
function shape(value) {
  if (Array.isArray(value)) return value.map(shape);
  if (value === null || typeof value !== 'object') return 'value';
  return Object.fromEntries(Object.entries(value).map(([name, member]) => [name, shape(member)]));
}

// Finds for each exchange of the first recording the one of the second that stands for the same step of the test.
function pairing(wanted, others, isWritten) {
  const known = partners(isWritten);
  const free = [...others];
  const twins = new Map();
  const asked = (one) => JSON.stringify([address(one), one.request.headers, one.request.body]);
  const addressLook = (one) => look(one.request.method + ' ' + address(one), isWritten);

  function pairBy(lookOf, waiting = wanted.filter((one) => !twins.has(one))) {
    const looks = new Map(free.map((candidate) => [candidate, lookOf(candidate)]));
    for (const one of waiting) {
      const ownLook = lookOf(one);
      const alike = free.filter((candidate) => looks.get(candidate) === ownLook);
      if (!alike.length) continue;
      const twin = alike.find((candidate) => known.agree(asked(one), asked(candidate))) ?? alike[0];
      known.learn(asked(one), asked(twin));
      known.learn(JSON.stringify(one.answer), JSON.stringify(twin.answer));
      twins.set(one, twin);
      free.splice(free.indexOf(twin), 1);
    }
  }

  // A test that waits for a result sees by chance what comes before it. The request is kept with the result.
  function dropChance() {
    const kept = new Set([...twins.keys()].map(addressLook));
    const isLone = (one) => one.request.method !== 'GET' || !kept.has(addressLook(one));
    const lone = free.filter(isLone);
    free.splice(0, free.length, ...lone);
    return wanted.filter((one) => !twins.has(one) && isLone(one));
  }

  pairBy(({ request, answer }) => JSON.stringify(look([request, answer], isWritten)));
  // A request can hold a short value that differs each time, a proof of work for example. Its answer still tells.
  pairBy(({ request, answer }) => JSON.stringify(look({ method: request.method, path: request.path, answer }, isWritten)));
  // What is left was asked at a moment that differs: a run still waits in one recording and has started in the other.
  const left = dropChance();
  pairBy((one) => JSON.stringify([addressLook(one), one.answer.status, shape(one.answer.body)]), left);
  return { twins, lone: { first: left.filter((one) => !twins.has(one)), second: free } };
}

function marked(book, one, twin) {
  const cookies = one.cookies?.map((value, at) => book.cookie(value, twin.cookies?.[at] ?? ''));
  const cookie = one.cookie && book.cookie(one.cookie, twin.cookie ?? '');
  const request = book.json(one.request, twin.request);
  const answer = book.json(one.answer, twin.answer);
  if (cookie) request.headers.cookie = cookie;
  if (cookies) answer.headers['set-cookie'] = cookies;
  return { test: one.test, server: one.server, request, answer };
}

// `first` and `second` are the parsed lines of two raw files of one test file. `unmatched` are the exchanges only one of
// them has, apart from what a waiting test saw by chance.
export function examplesOf(first, second, isWritten) {
  const { recordedAt } = first.find((line) => line.recordedAt);
  const settingsOf = (lines) => new Map(lines.filter(({ settings }) => settings).map(({ server, settings }) => [server, settings]));
  const [firstSettings, secondSettings] = [settingsOf(first), settingsOf(second)];
  const others = groups(second);
  const examples = [];
  const unmatched = [];
  for (const [group, lines] of groups(first)) {
    const { server } = lines[0];
    const names = settingNames(firstSettings.get(server), secondSettings.get(server) ?? {});
    const book = markBook({ isWritten, recordedAt, names });
    const wanted = withoutRepeats(lines.map(exchange), isWritten);
    const { twins, lone } = pairing(wanted, withoutRepeats((others.get(group) ?? []).map(exchange), isWritten), isWritten);
    for (const one of wanted) if (twins.has(one)) examples.push(marked(book, one, twins.get(one)));
    for (const [name, list] of Object.entries(lone)) unmatched.push(...list.map((one) => ({ recording: name, ...one })));
  }
  return { examples, unmatched };
}
