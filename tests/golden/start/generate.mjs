// SPDX-License-Identifier: Apache-2.0
// What the old code answers when a visitor starts without an account: the calculation the browser does first, the limits
// per network and per day, the projects a visitor may make, the hand-over to an account in the same browser, and the end
// of the visitor's workspace on the test clock. Two old functions as cases: the key of a network and the check of a
// calculation.
import { createHash } from 'node:crypto';
import { oldApi } from '../bench/old-api.mjs';

const secret = 'g25-made-up-auth-secret-000000000000000000';
const minute = 60_000;
const hour = 60 * minute;
const day = 24 * hour;
const second = 1000;
const startFiles = ['apps/api/src/anonymous-workspaces.ts', 'apps/api/src/browser-auth.controller.ts', 'apps/api/src/browser-auth.ts',
  'apps/web/src/lib/visitor.ts', 'apps/api/test/anonymous-start.test.mjs'];
const proofShown = '<a proof that solves the challenge>';

// Each start in its own browser, from `network`: the calculation is done the way the web app does it.
function starter(bench, visitor) {
  let proofs = 0;
  return async (name, network, { browser = bench.browser(network), late = 0, proof } = {}) => {
    const asked = await browser.step(name + ': the calculation', { path: '/api/auth/anonymous' });
    const { challenge, bits } = asked.json;
    const solved = proof ?? (await visitor.solveChallenge(challenge, bits));
    bench.later(late);
    proofs += 1;
    const shown = { challenge, proof: proof ?? proofShown };
    const started = await browser.step(name, { method: 'POST', path: '/api/auth/anonymous', body: { challenge, proof: solved }, shown });
    return { browser, challenge, solved, started };
  };
}

async function starts(bench, visitor) {
  const start = starter(bench, visitor);
  const first = await start('a visitor starts', '203.0.113.10');
  const token = first.browser.cookie('pinler-id.session_token');
  await first.browser.step('who the visitor is', { path: '/v1/auth/session', headers: { authorization: 'PinlerSession ' + token } });
  await first.browser.step('starting again in the same browser', { method: 'POST', path: '/api/auth/anonymous',
    body: { challenge: first.challenge, proof: first.solved }, shown: { challenge: first.challenge, proof: proofShown } });
  await bench.browser('203.0.113.11').step('the same calculation in another browser', { method: 'POST', path: '/api/auth/anonymous',
    body: { challenge: first.challenge, proof: first.solved }, shown: { challenge: first.challenge, proof: proofShown } });
  const refused = bench.browser('203.0.113.12');
  const asked = (await refused.step('a calculation to send wrong', { path: '/api/auth/anonymous' })).json;
  const send = (name, body, headers, shown) => refused.step(name, { method: 'POST', path: '/api/auth/anonymous', body, headers, shown });
  await send('a proof in capitals', { challenge: asked.challenge, proof: 'ABC' });
  await send('a proof of 33 signs', { challenge: asked.challenge, proof: 'a'.repeat(33) });
  await send('a proof that is a number', { challenge: asked.challenge, proof: 42 });
  await send('no challenge', { proof: 'abc' });
  // The signature is new in each run, so the file names the change instead of the changed value.
  await send('a challenge with another signature', { challenge: asked.challenge.slice(0, -4) + 'AAAA', proof: 'abc' }, undefined,
    { challenge: '<the challenge of "a calculation to send wrong", its last 4 signs replaced by AAAA>', proof: 'abc' });
  await send('a member the body may not carry', { challenge: asked.challenge, proof: 'abc', name: 'Visitor' });
  await refused.step('a body that is a list', { method: 'POST', path: '/api/auth/anonymous', raw: '[]' });
  await send('a start from another site', { challenge: asked.challenge, proof: 'abc' }, { origin: 'https://other.example.test' });
  await start('a proof that falls short', '203.0.113.13', { proof: '0' });
  await start('at the end of the 5 minutes the calculation still counts', '203.0.113.14', { late: 5 * minute - second });
  await start('5 minutes and 1 second later it has ended', '203.0.113.15', { late: 5 * minute });
}

async function limits(bench, visitor) {
  const start = starter(bench, visitor);
  for (let count = 1; count <= 4; count += 1) await start('start ' + count + ' from one network within an hour', '198.51.100.20');
  for (let count = 1; count <= 3; count += 1) await start('start ' + count + ' from one IPv6 /64 network', '2001:db8:1:2::' + count);
  await start('a fourth address of the same /64', '2001:db8:1:2:ffff::9');
  await start('the next /64 counts apart', '2001:db8:1:3::1');
  await start('an IPv4 address written as IPv6 counts as the IPv4 address', '::ffff:198.51.100.20');
  for (let hourCount = 2; hourCount <= 3; hourCount += 1) {
    bench.later(hour);
    for (let count = 1; count <= 3; count += 1) {
      await start('an hour later, start ' + count + ' of hour ' + hourCount + ' from the first network', '198.51.100.20');
    }
  }
  bench.later(hour);
  await start('the 10th start of a day from one network', '198.51.100.20');
  await start('the 11th start of a day from one network', '198.51.100.20');
}

async function dailyLimit(bench, visitor) {
  const start = starter(bench, visitor);
  for (let network = 1; network <= 7; network += 1) {
    const starts = network === 7 ? 2 : 3;
    for (let count = 1; count <= starts; count += 1) await start('start ' + count + ' from network ' + network, '192.0.2.' + (30 + network));
  }
  await start('the 21st start of the day on this installation', '192.0.2.40');
}

async function quotasAndHandOver(bench, visitor) {
  const start = starter(bench, visitor);
  const { browser } = await start('a visitor starts', '203.0.113.50');
  const token = browser.cookie('pinler-id.session_token');
  const asVisitor = (body) => ({ method: body === undefined ? 'GET' : 'POST', path: '/v1/projects', body,
    headers: { authorization: 'PinlerSession ' + token } });
  for (let count = 1; count <= 4; count += 1) {
    await browser.step('project ' + count + ' of a visitor', asVisitor({ name: 'Visit ' + count, domain: 'visit' + count + '.example' }));
  }
  await browser.step('the visitor\'s projects', asVisitor());
  const asked = await browser.step('the visitor asks for a mail link in the same browser', { method: 'POST', path: '/api/auth/sign-in/magic-link',
    body: { email: 'vic.visitor@example.test', callbackURL: '/projects' } });
  const link = new URL(asked.mails.at(-1).text.match(/https?:\/\/\S+/)[0]);
  await browser.step('the link opens the new account with the visitor\'s work', { path: link.pathname + link.search });
  const account = browser.cookie('pinler-id.session_token');
  await browser.step('who is signed in now', { path: '/v1/auth/session', headers: { authorization: 'PinlerSession ' + account } });
  await browser.step('the projects moved to the account', { path: '/v1/projects', headers: { authorization: 'PinlerSession ' + account } });
  await browser.step('the visitor\'s session is gone', { path: '/v1/auth/session', headers: { authorization: 'PinlerSession ' + token } });
  await browser.step('an account makes a fourth project', { method: 'POST', path: '/v1/projects',
    body: { name: 'Visit 4', domain: 'visit4.example' }, headers: { authorization: 'PinlerSession ' + account } });
  await browser.step('starting while signed in', { method: 'POST', path: '/api/auth/anonymous', body: { challenge: 'x', proof: 'y' } });
}

async function lifetime(bench, visitor) {
  const start = starter(bench, visitor);
  const { browser } = await start('a visitor starts', '203.0.113.60');
  const token = browser.cookie('pinler-id.session_token');
  const who = { path: '/v1/auth/session', headers: { authorization: 'PinlerSession ' + token } };
  bench.later(7 * day - 2 * second);
  await browser.step('6 days 23 hours 59 minutes 59 seconds later the visitor is in', who);
  await browser.step('at exactly 7 days', who);
  await browser.step('7 days and 1 second later', who);
  await bench.change('the hourly sweep of ended visitor workspaces runs', () => bench.app.get(bench.visitors).sweep());
  await browser.step('after the sweep', who);
}

const addresses = [
  '192.0.2.1', '192.0.2.255', '198.51.100.7', '203.0.113.200', '10.0.0.1', '127.0.0.1', '0.0.0.0', '255.255.255.255', '1.2.3.4',
  '100.64.0.1', '::ffff:192.0.2.1', '::FFFF:192.0.2.1', '::ffff:c000:0201', '::1', '::', '2001:db8::1', '2001:db8::2',
  '2001:db8:0:0:1::1', '2001:db8:0:1::1', '2001:0db8:0000:0001:0000:0000:0000:0001', '2001:DB8:0:1::1', '2001:db8:0:1:ffff:ffff:ffff:ffff',
  'fe80::1%eth0', 'fe80::1%2', 'fe80::1', '2001:db8::192.0.2.1', '64:ff9b::192.0.2.1', '2001:db8:a:b:c:d:e:f', '2001:db8:a:b::',
  '1::', '1:2:3:4:5:6:7:8', '1:2:3:4::8', 'not an address', '', '192.0.2.256', '192.0.2', '2001:db8:::1', '[2001:db8::1]', ' 192.0.2.1',
  '2001:db8::1/64',
];

async function functions(tools, visitor) {
  const before = process.env.PINLER_AUTH_SECRET;
  process.env.PINLER_AUTH_SECRET = secret;
  try {
    const old = await tools.old('apps/api/dist/anonymous-workspaces.js');
    const visitors = new old.AnonymousWorkspaces(undefined);
    await tools.cases('network-key', ['apps/api/src/anonymous-workspaces.ts'], (address) => ({ network: old.networkOf(address),
      key: visitors.clientKey(address) }), addresses.map((address) => [address]));
    const now = Date.parse('2026-03-02T09:00:00.000Z');
    const made = (version, ends, nonce) => {
      const body = version + '.' + ends + '.' + nonce;
      return body + '.' + visitors.sign(body);
    };
    const right = made('v1', now + 5 * minute, '0123456789abcdef0123456789abcdef');
    const proof = await visitor.solveChallenge(right, visitors.proofBits);
    const short = ['0', '1', '2', '3'].find((candidate) => !isEnough(old, right, candidate, visitors.proofBits));
    const inputs = [
      [right, proof, now], [right, proof, now + 5 * minute], [right, proof, now + 5 * minute + 1], [right, short, now],
      [right, proof.toUpperCase() + 'A', now], [right, 'a'.repeat(33), now], [right, 42, now], [right, '', now],
      [right.slice(0, -1) + (right.endsWith('A') ? 'B' : 'A'), proof, now], [made('v2', now + 5 * minute, '0123456789abcdef0123456789abcdef'), proof, now],
      [made('v1', now + 5 * minute, '0123456789ABCDEF0123456789ABCDEF'), proof, now], [right + ' ', proof, now], [null, proof, now],
    ];
    await tools.cases('start-calculation', ['apps/api/src/anonymous-workspaces.ts', 'apps/web/src/lib/visitor.ts'],
      (challenge, given, moment) => visitors.verify(challenge, given, moment), inputs);
  } finally {
    if (before === undefined) delete process.env.PINLER_AUTH_SECRET;
    else process.env.PINLER_AUTH_SECRET = before;
  }
}

function isEnough(old, challenge, proof, bits) {
  return old.leadingZeroBits(createHash('sha256').update(challenge + ':' + proof).digest()) >= bits;
}

export default async function generate(tools) {
  const visitor = await tools.old('apps/web/src/lib/visitor.ts');
  const { AnonymousWorkspaces } = await tools.old('apps/api/dist/anonymous-workspaces.js');
  const bench = await oldApi(tools, { settings: { PINLER_ANONYMOUS_DAILY_LIMIT: '20' } });
  bench.visitors = AnonymousWorkspaces;
  try {
    await starts(bench, visitor);
    tools.file('start.json', bench.file({ from: startFiles }));
    await limits(bench, visitor);
    tools.file('network-limits.json', bench.file({ from: startFiles }));
    bench.later(2 * day);
    await dailyLimit(bench, visitor);
    tools.file('daily-limit.json', bench.file({ from: startFiles }));
    bench.later(2 * day);
    await quotasAndHandOver(bench, visitor);
    tools.file('quotas-and-hand-over.json', bench.file({ from: [...startFiles, 'apps/api/src/research.service.ts'] }));
    bench.later(2 * day);
    await lifetime(bench, visitor);
    tools.file('lifetime.json', bench.file({ from: startFiles }));
  } finally {
    await bench.close();
  }
  await functions(tools, visitor);
}
