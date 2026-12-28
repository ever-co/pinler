// SPDX-License-Identifier: Apache-2.0
// What the old sign-in answers: the checks every call below /api/auth/ meets, a link in a mail, an address and a password,
// what a person meets when a method is switched off or the mail server is down. Each file starts from an old server that
// has just started, or from the people it names, so it can be replayed alone.
import { authSecret, oldApi, webOrigin } from '../bench/old-api.mjs';

const operatorKey = 'g25-operator-key-made-up-000000000000000';
const minute = 60_000;
const hour = 60 * minute;
const second = 1000;
const twelve = 'twelve chars';
const surfaceFiles = ['apps/api/src/browser-auth.controller.ts', 'apps/api/src/browser-auth.ts'];
const providerFiles = ['apps/api/src/browser-auth.ts', 'apps/api/src/browser-auth.controller.ts', 'apps/api/test/linked-sign-in.test.mjs',
  'apps/api/test/fixtures/account-identity.mjs', 'apps/api/test/fixtures/social-identities.mjs'];
const mailLinkFiles = ['apps/api/src/browser-auth.ts', 'apps/api/src/browser-auth.controller.ts', 'apps/api/test/browser-auth.test.mjs'];
const passwordFiles = ['apps/api/src/browser-auth.ts', 'apps/api/src/browser-auth.controller.ts', 'apps/api/test/browser-auth.test.mjs'];

const auth = (path, body, headers = {}) => ({ method: body === undefined ? 'GET' : 'POST', path: '/api/auth/' + path, body, headers });
const raw = (path, text, headers = {}) => ({ method: 'POST', path: '/api/auth/' + path, raw: text, headers });
const sessionOf = (browser) => ({ path: '/v1/auth/session', headers: { authorization: 'PinlerSession ' + browser.cookie('pinler-id.session_token') } });
const holding = (token) => ({ path: '/v1/auth/session', headers: { authorization: 'PinlerSession ' + token } });
const linkIn = (answer, part) => {
  const text = answer.mails.at(-1)?.text ?? '';
  const found = text.match(/https?:\/\/\S+/);
  if (!found) throw new Error('The step got no mail with a link: ' + answer.status + ' ' + answer.text);
  const address = new URL(found[0]);
  if (!address.pathname.includes(part)) throw new Error('The last mail holds no link to ' + part);
  return address.pathname + address.search;
};

// Every network may call each path a few times only, so each group of cases has a network of its own.
function networks() {
  let count = 0;
  return () => {
    count += 1;
    return '203.0.113.' + count;
  };
}

async function surface(bench) {
  const next = networks();
  const browser = () => bench.browser(next());
  const one = browser();
  await one.step('the methods of an installation with every method', { path: '/v1/auth/methods' });
  await one.step('a POST path that does not exist', auth('sign-in/unknown', {}));
  await one.step('a GET path that does not exist', auth('unknown'));
  await one.step('a GET of a path that only takes POST', auth('sign-in/email'));
  await one.step('a callback of a provider that does not exist', auth('callback/unknown'));
  await one.step('a reset link with a sign outside the alphabet', auth('reset-password/abc.def'));
  await one.step('a reset link of 257 characters', auth('reset-password/' + 'a'.repeat(257)));
  await one.step('a PUT', { method: 'PUT', path: '/api/auth/sign-out', body: {} });
  await one.step('error goes to the start page with a mark', auth('error'));
  await one.step('error with a query keeps the same answer', auth('error?error=state_not_found'));

  const valid = { email: 'origin@example.test', password: 'a wrong password' };
  for (const [name, origin] of [['another site', 'https://other.example.test'], ['no origin', undefined],
    ['the origin with a slash at the end', 'http://localhost:4311/'], ['the origin in capitals', 'HTTP://LOCALHOST:4311'],
    ['the same host on another port', 'http://localhost:4312'], ['the origin "null"', 'null']]) {
    await browser().step('a POST from ' + name + ' is refused', auth('sign-in/email', valid, { origin }));
  }
  const body = browser();
  await body.step('a body sent as text', raw('sign-in/email', JSON.stringify(valid), { 'content-type': 'text/plain' }));
  await body.step('a body that is a list', raw('sign-in/email', '[]'));
  await body.step('a body that is null', raw('sign-in/email', 'null'));
  await body.step('a body that is a number', raw('sign-in/email', '42'));
  await body.step('a body that is no JSON', raw('sign-in/email', '{"email":'));
  await body.step('a member the path does not take', auth('sign-in/email', { ...valid, name: 'Extra' }));
  await body.step('a member of another path', auth('sign-in/magic-link', { email: 'origin@example.test', password: 'x' }));
  const filler = 16_384 - JSON.stringify({ email: 'origin@example.test', password: '' }).length;
  await browser().step('a body of 16,384 bytes is read', auth('sign-in/email', { email: 'origin@example.test', password: 'p'.repeat(filler) }));
  await browser().step('a body of 16,385 bytes is refused', auth('sign-in/email', { email: 'origin@example.test', password: 'p'.repeat(filler + 1) }));

  const destinations = [
    ['a path', '/projects'], ['the start page', '/'], ['a path without a slash', 'projects'],
    ['the full address with query and fragment', 'http://localhost:4311/projects?tab=1#runs'],
    ['another site', 'https://other.example.test/'], ['an address without a scheme', '//other.example.test/'],
    ['a backslash', '/\\other.example.test'], ['a control character', '/a\u0007b'], ['a line break', '/a\nb'],
    ['an empty text', ''], ['a number', 42], ['a user part', 'http://user:secret@localhost:4311/'],
    ['a script address', 'javascript:alert(1)'], ['another port', 'http://localhost:4312/'],
    ['2,048 characters', '/' + 'd'.repeat(2047)], ['2,049 characters', '/' + 'd'.repeat(2048)],
  ];
  for (const [name, callbackURL] of destinations) {
    await browser().step('return address: ' + name, auth('sign-in/magic-link', { email: 'return@example.test', callbackURL }));
  }
  await browser().step('the error address is checked the same way', auth('sign-in/social',
    { provider: 'google', errorCallbackURL: 'https://other.example.test/', disableRedirect: true }));
  await browser().step('the address after a reset is checked the same way', auth('request-password-reset',
    { email: 'return@example.test', redirectTo: '//other.example.test/' }));

  const prompts = [
    ['Ever ID with prompt create opens the registration form', { provider: 'ever-id', additionalParams: { prompt: 'create' } }],
    ['prompt login is refused', { provider: 'ever-id', additionalParams: { prompt: 'login' } }],
    ['a second parameter is refused', { provider: 'ever-id', additionalParams: { prompt: 'create', login_hint: 'one@example.test' } }],
    ['parameters as a list are refused', { provider: 'ever-id', additionalParams: ['create'] }],
    ['parameters that are null are refused', { provider: 'ever-id', additionalParams: null }],
    ['prompt create for another provider is refused', { provider: 'github', additionalParams: { prompt: 'create' } }],
  ];
  for (const [name, request] of prompts) {
    await browser().step(name, auth('sign-in/social', { ...request, callbackURL: '/projects', disableRedirect: true }));
  }

  const session = browser();
  await session.step('who is signed in, without a header', { path: '/v1/auth/session' });
  await session.step('a session of 31 characters', { path: '/v1/auth/session', headers: { authorization: 'PinlerSession ' + 's'.repeat(31) } });
  await session.step('a session nobody has', { path: '/v1/auth/session', headers: { authorization: 'PinlerSession ' + 's'.repeat(32) } });
  await session.step('a key in place of a session', { path: '/v1/auth/session', headers: { authorization: 'Bearer ' + operatorKey } });
}

async function limits(bench) {
  const next = networks();
  const wrong = { email: 'limits@example.test', password: 'a wrong password' };
  const fast = bench.browser('198.18.0.1');
  for (let count = 1; count <= 4; count += 1) {
    await fast.step('sign-in ' + count + ' within 10 seconds from one network', auth('sign-in/email', wrong));
  }
  await bench.browser('198.18.0.2').step('another network is not counted with it', auth('sign-in/email', wrong));
  const ipv6 = bench.browser('2001:db8:0:1::1');
  for (let count = 1; count <= 3; count += 1) await ipv6.step('sign-in ' + count + ' from one IPv6 address', auth('sign-in/email', wrong));
  await bench.browser('2001:db8:0:1::2').step('a neighbour in the same /64 network', auth('sign-in/email', wrong));
  const slow = bench.browser('198.18.0.3');
  for (let count = 1; count <= 4; count += 1) {
    await slow.step('a caller who tries every 9 seconds, try ' + count, auth('sign-in/email', wrong));
    bench.later(8 * second);
  }
  bench.later(20 * second);
  const signUp = bench.browser('198.18.0.4');
  for (let count = 1; count <= 4; count += 1) {
    await signUp.step('sign-up ' + count + ' within 10 seconds', auth('sign-up/email', { name: 'Limit', email: 'limit-' + count + '@example.test', password: 'short' }));
  }
  const reset = bench.browser('198.18.0.5');
  for (let count = 1; count <= 4; count += 1) {
    await reset.step('reset request ' + count + ' within 60 seconds', auth('request-password-reset', { email: 'nobody-' + count + '@example.test' }));
  }
  const link = bench.browser('198.18.0.6');
  for (let count = 1; count <= 6; count += 1) {
    await link.step('mail link request ' + count + ' within 60 seconds', auth('sign-in/magic-link', { email: 'nobody-' + count + '@example.test' }));
  }
  bench.later(61 * second);
  await link.step('after 60 seconds a mail link may be asked again', auth('sign-in/magic-link', { email: 'nobody-7@example.test' }));
  const opening = bench.browser('198.18.0.7');
  for (let count = 1; count <= 6; count += 1) {
    await opening.step('opening an unknown mail link ' + count + ' within 60 seconds', auth('magic-link/verify?token=' + 'u'.repeat(32) + '&callbackURL=%2F'));
  }
  const reads = bench.browser('198.18.0.8');
  for (let count = 1; count <= 4; count += 1) await reads.step('reading the error page ' + count + ' times', auth('error'));
  void next;
}

async function mailLink(bench) {
  const ask = (browser, name, body) => browser.step(name, auth('sign-in/magic-link', body));
  const marie = bench.browser('192.0.2.11');
  await ask(marie, 'an address that is no address', { email: 'not-an-address', callbackURL: '/' });
  await ask(marie, 'no address', { callbackURL: '/' });
  const asked = await ask(marie, 'a new address asks for a link', { email: 'Marie.Link@Example.TEST', callbackURL: '/projects?tab=1' });
  const link = linkIn(asked, '/magic-link/verify');
  const opened = await marie.step('the link opens a new account and its workspace', auth(link.slice('/api/auth/'.length)));
  await marie.step('who is signed in', sessionOf(marie));
  await marie.step('the address is kept in lower case', { path: '/v1/workspaces', headers: { authorization: 'PinlerSession ' + marie.cookie('pinler-id.session_token') } });
  const other = bench.browser('192.0.2.12');
  await other.step('the same link a second time', auth(link.slice('/api/auth/'.length)));
  await other.step('a link nobody was sent', auth('magic-link/verify?token=' + 'Unknown0Token0Of0Thirty0Two0Sign' + '&callbackURL=%2Fprojects'));
  await other.step('a link without a token', auth('magic-link/verify?callbackURL=%2F'));
  const known = await ask(other, 'a known address gets the same answer', { email: 'marie.link@example.test', callbackURL: '/' });
  const late = linkIn(known, '/magic-link/verify');
  bench.later(10 * minute - 2 * second);
  await other.step('9 minutes 59 seconds later the link still opens', auth(late.slice('/api/auth/'.length)));
  const again = await ask(other, 'one more link', { email: 'marie.link@example.test', callbackURL: '/' });
  const atEnd = linkIn(again, '/magic-link/verify');
  bench.later(10 * minute - second);
  await other.step('at exactly 10 minutes the link still opens', auth(atEnd.slice('/api/auth/'.length)));
  const last = await ask(other, 'a last link', { email: 'marie.link@example.test', callbackURL: '/' });
  const ended = linkIn(last, '/magic-link/verify');
  bench.later(10 * minute);
  await other.step('10 minutes and 1 second later the link is no longer valid', auth(ended.slice('/api/auth/'.length)));
  void opened;

  const prepared = bench.browser('192.0.2.13');
  await prepared.step('someone registers an address with a password and never proves it', auth('sign-up/email',
    { name: 'Not The Owner', email: 'prepared@example.test', password: 'a password of someone else' }));
  const owner = bench.browser('192.0.2.14');
  const proof = await ask(owner, 'the owner of the address asks for a mail link', { email: 'prepared@example.test', callbackURL: '/' });
  await owner.step('the link proves the address', auth(linkIn(proof, '/magic-link/verify').slice('/api/auth/'.length)));
  await owner.step('the owner is signed in', sessionOf(owner));
  await prepared.step('the password of the other person is gone', auth('sign-in/email',
    { email: 'prepared@example.test', password: 'a password of someone else' }));
}

async function password(bench, signJWT) {
  const ana = bench.browser('192.0.2.21');
  const signUp = (browser, name, body) => browser.step(name, auth('sign-up/email', body));
  const signIn = (browser, name, body) => browser.step(name, auth('sign-in/email', body));
  const base = { name: 'Ana Lima', email: 'ana.password@example.test', callbackURL: '/' };
  await signUp(ana, 'a password of 11 characters', { ...base, password: 'p'.repeat(11) });
  await signUp(ana, 'a password of 129 characters', { ...base, password: 'p'.repeat(129) });
  await signUp(bench.browser('192.0.2.22'), 'an address that is no address', { ...base, email: 'not-an-address', password: twelve });
  await signUp(bench.browser('192.0.2.23'), 'no name', { email: 'noname@example.test', password: twelve });
  await signUp(bench.browser('192.0.2.24'), 'an empty name', { ...base, name: '', email: 'emptyname@example.test', password: twelve });
  const first = await signUp(bench.browser('192.0.2.25'), 'a password of 12 characters', { ...base, password: twelve });
  await signUp(bench.browser('192.0.2.26'), 'a password of 128 characters', { ...base, email: 'long.password@example.test', password: 'p'.repeat(128) });
  await signUp(bench.browser('192.0.2.27'), 'the same address before it is proven', { ...base, name: 'Ana Second', password: 'another password' });
  const before = bench.browser('192.0.2.28');
  await signIn(before, 'signing in before the address is proven sends the mail again', { email: base.email, password: twelve });
  const proof = linkIn(first, '/verify-email');
  await before.step('the link of the first mail proves the address and signs in', auth(proof.slice('/api/auth/'.length)));
  await before.step('who is signed in', sessionOf(before));
  await bench.browser('192.0.2.29').step('the link of the proof a second time', auth(proof.slice('/api/auth/'.length)));
  await bench.browser('192.0.2.30').step('a link of a proof that is no token', auth('verify-email?token=not-a-token&callbackURL=%2F'));
  const nobody = await signJWT({ email: 'nobody@example.test' }, authSecret, 3600);
  await bench.browser('192.0.2.200').step('a link of a proof, signed right, for an address nobody has', auth('verify-email?token=' + nobody + '&callbackURL=%2F'));
  await signUp(bench.browser('192.0.2.31'), 'a proven address signs up again', { ...base, name: 'Somebody Else', password: 'another password' });
  const wrong = bench.browser('192.0.2.32');
  await signIn(wrong, 'a wrong password', { email: base.email, password: 'not the password' });
  await signIn(wrong, 'an unknown address', { email: 'unknown@example.test', password: twelve });
  await signIn(bench.browser('192.0.2.33'), 'a password of 129 characters at sign-in', { email: base.email, password: 'p'.repeat(129) });
  await signIn(bench.browser('192.0.2.34'), 'an address in capitals', { email: 'ANA.PASSWORD@EXAMPLE.TEST', password: twelve });
  const short = bench.browser('192.0.2.35');
  await signIn(short, 'remember me off', { email: base.email, password: twelve, rememberMe: false });
  await short.step('a session without remember me', sessionOf(short));
  const ana2 = bench.browser('192.0.2.36');
  await signIn(ana2, 'the right password', { email: base.email, password: twelve, callbackURL: '/projects' });
  await ana2.step('who is signed in', sessionOf(ana2));
  const ended = sessionOf(ana2);
  await ana2.step('sign-out', auth('sign-out', { disableRedirect: true }));
  await ana2.step('the session after sign-out', ended);
  await ana2.step('a second sign-out', auth('sign-out', { disableRedirect: true }));

  const proofLate = await signUp(bench.browser('192.0.2.37'), 'a sign-up whose proof comes late', { name: 'Late', email: 'late@example.test', password: twelve });
  bench.later(hour);
  await bench.browser('192.0.2.38').step('a link of a proof one hour later', auth(linkIn(proofLate, '/verify-email').slice('/api/auth/'.length)));

  const normal = bench.browser('192.0.2.39');
  const composed = 'Crème brûlée is twelve';
  const decomposed = composed.normalize('NFD');
  const wide = await signUp(normal, 'a password in composed letters', { name: 'Ümit', email: 'composed@example.test', password: composed });
  await normal.step('its proof', auth(linkIn(wide, '/verify-email').slice('/api/auth/'.length)));
  await signIn(bench.browser('192.0.2.40'), 'the same password in decomposed letters', { email: 'composed@example.test', password: decomposed });
  await signIn(bench.browser('192.0.2.41'), 'the same password in full-width letters', { email: 'composed@example.test', password: composed.normalize('NFKC').replace('C', 'Ｃ') });

  const forgot = bench.browser('192.0.2.42');
  const request = await forgot.step('a known address asks for a reset', auth('request-password-reset', { email: base.email, redirectTo: '/reset-password' }));
  await bench.browser('192.0.2.43').step('an unknown address gets the same answer', auth('request-password-reset', { email: 'unknown@example.test', redirectTo: '/reset-password' }));
  await bench.browser('192.0.2.44').step('a reset without an address to return to', auth('request-password-reset', { email: base.email }));
  const reset = linkIn(request, '/reset-password/');
  const opened = await forgot.step('the reset link leads to the reset page with its token', auth(reset.slice('/api/auth/'.length)));
  const token = new URL(opened.headers.get('location'), 'http://localhost:4311').searchParams.get('token');
  await forgot.step('a reset link that does not exist', auth('reset-password/NoSuchToken0000000000?callbackURL=%2Freset-password'));
  const signedIn = bench.browser('192.0.2.45');
  await signIn(signedIn, 'a session before the reset', { email: base.email, password: twelve });
  await forgot.step('a new password of 11 characters', auth('reset-password', { token, newPassword: 'n'.repeat(11) }));
  await forgot.step('a new password of 129 characters', auth('reset-password', { token, newPassword: 'n'.repeat(129) }));
  await forgot.step('a new password of 12 characters', auth('reset-password', { token, newPassword: 'new password' }));
  await forgot.step('the same token a second time', auth('reset-password', { token, newPassword: 'newer password' }));
  await signedIn.step('the session from before the reset has ended', sessionOf(signedIn));
  await signIn(bench.browser('192.0.2.46'), 'the old password', { email: base.email, password: twelve });
  await signIn(bench.browser('192.0.2.47'), 'the new password', { email: base.email, password: 'new password' });

  const noPassword = bench.browser('192.0.2.48');
  const linkMail = await noPassword.step('a person of a mail link asks for a link', auth('sign-in/magic-link', { email: 'linked.only@example.test', callbackURL: '/' }));
  await noPassword.step('the link makes the account', auth(linkIn(linkMail, '/magic-link/verify').slice('/api/auth/'.length)));
  await signIn(bench.browser('192.0.2.49'), 'a person without a password', { email: 'linked.only@example.test', password: twelve });
  const given = await bench.browser('192.0.2.50').step('they ask for a reset', auth('request-password-reset', { email: 'linked.only@example.test', redirectTo: '/reset-password' }));
  const giving = bench.browser('192.0.2.51');
  const target = await giving.step('the reset link', auth(linkIn(given, '/reset-password/').slice('/api/auth/'.length)));
  const fresh = new URL(target.headers.get('location'), 'http://localhost:4311').searchParams.get('token');
  await giving.step('the reset gives them a password', auth('reset-password', { token: fresh, newPassword: twelve }));
  await signIn(bench.browser('192.0.2.52'), 'they sign in with it', { email: 'linked.only@example.test', password: twelve });
  const lateReset = await bench.browser('192.0.2.53').step('a reset asked for and opened one hour later', auth('request-password-reset', { email: 'linked.only@example.test', redirectTo: '/reset-password' }));
  bench.later(hour);
  await bench.browser('192.0.2.54').step('the reset link after one hour', auth(linkIn(lateReset, '/reset-password/').slice('/api/auth/'.length)));
}

async function mailDown(bench) {
  const ready = await bench.person('ready', { email: 'ready.down@example.test', name: 'Ready Down', password: twelve });
  await bench.stopMail();
  const down = (network) => bench.browser(network);
  await down('192.0.2.61').step('sign-up while the mail server is down', auth('sign-up/email', { name: 'Down', email: 'down@example.test', password: twelve }));
  await down('192.0.2.62').step('sign-in of an unproven address while the mail server is down', auth('sign-in/email', { email: 'down@example.test', password: twelve }));
  await down('192.0.2.63').step('a reset of a known address while the mail server is down', auth('request-password-reset', { email: ready.email, redirectTo: '/reset-password' }));
  await down('192.0.2.64').step('a reset of an unknown address while the mail server is down', auth('request-password-reset', { email: 'unknown@example.test', redirectTo: '/reset-password' }));
  await down('192.0.2.65').step('a mail link while the mail server is down', auth('sign-in/magic-link', { email: 'marie.link@example.test', callbackURL: '/' }));
  await down('192.0.2.66').step('a password sign-in needs no mail', auth('sign-in/email', { email: ready.email, password: twelve }));
}

async function switchedOff(tools) {
  const bench = await oldApi(tools, { settings: { PINLER_AUTH_SMTP_URL: undefined, PINLER_AUTH_EMAIL_FROM: undefined, PINLER_API_KEYS: JSON.stringify({ operator: operatorKey }) } });
  try {
    const browser = bench.browser('192.0.2.71');
    await browser.step('the methods of an installation without sign-in', { path: '/v1/auth/methods' });
    await browser.step('a POST below /api/auth/', auth('sign-in/email', { email: 'off@example.test', password: twelve }));
    await browser.step('a GET below /api/auth/', auth('list-accounts'));
    await browser.step('the error page', auth('error'));
    await browser.step('a path that does not exist', auth('unknown', {}));
    await browser.step('a callback', auth('callback/ever-id?code=x&state=y'));
    await browser.step('the keys of an account', auth('integration-keys'));
    await browser.step('a start without an account, the calculation', auth('anonymous'));
    await browser.step('a start without an account', auth('anonymous', { challenge: 'x', proof: 'y' }));
    await browser.step('who is signed in', { path: '/v1/auth/session', headers: { authorization: 'PinlerSession ' + 's'.repeat(32) } });
    await browser.step('an operator key still opens its workspace', { path: '/v1/workspace/members', headers: { authorization: 'Bearer ' + operatorKey } });
    return bench.file({ from: surfaceFiles });
  } finally {
    await bench.close();
  }
}

// The stand-ins of the old tests answer for the issuer and the four providers. A code they hand out is random, so it gets a
// mark of its own before the browser brings it back.
function standIns(bench, issuer, social, origin) {
  let codes = 0;
  const back = (path) => {
    const code = new URL(path, origin).searchParams.get('code');
    if (code) {
      codes += 1;
      bench.name(code, 'code of the provider:' + codes);
    }
    return path.slice('/api/auth/'.length);
  };
  const stateOf = (answer) => new URL(answer.json.url).searchParams.get('state');
  return {
    stateOf,
    everId: (answer, subject, email, claims) => back(issuer.authorize(answer.json.url, origin, subject, email, claims)),
    social: (answer, provider, id, email, verified) => back(social.authorize(answer.json.url, origin, provider, id, email, verified)),
  };
}

const start = (browser, name, provider, extra = {}) =>
  browser.step(name, auth('sign-in/social', { provider, callbackURL: '/projects', errorCallbackURL: '/sign-in', disableRedirect: true, ...extra }));
const connect = (browser, name, provider) =>
  browser.step(name, auth('link-social', { provider, callbackURL: '/settings', errorCallbackURL: '/settings?failed=1', disableRedirect: true }));

// The stand-ins of the old tests always answer; here one address of a provider answers 500 for one step.
async function withoutProfile(address, act) {
  const standIn = globalThis.fetch;
  globalThis.fetch = (input, init) => {
    const url = typeof input === 'string' ? input : String(input.url ?? input);
    if (url === address) return Promise.resolve(new Response('', { status: 500 }));
    return standIn(input, init);
  };
  try {
    return await act();
  } finally {
    globalThis.fetch = standIn;
  }
}

async function providers(bench, issuer, social) {
  const at = standIns(bench, issuer, social, webOrigin);
  const pia = await bench.person('pia', { email: 'pia.password@example.test', name: 'Pia Password', password: twelve });

  const eve = bench.browser('192.0.2.101');
  const first = await start(eve, 'Ever ID: the start gives the address of the issuer and a cookie of the attempt', 'ever-id');
  const returned = at.everId(first, 'subject-eve', 'eve.issuer@example.test');
  await eve.step('Ever ID: the issuer sends a new person back, an account opens', auth(returned));
  await eve.step('Ever ID: who is signed in', sessionOf(eve));
  await eve.step('Ever ID: the methods of the account', auth('list-accounts'));
  await bench.browser('192.0.2.102').step('Ever ID: the same return a second time', auth(returned));
  const twice = bench.browser('192.0.2.103');
  const again = await start(twice, 'Ever ID: the same person starts again', 'ever-id');
  await twice.step('Ever ID: the same identity opens the same account', auth(at.everId(again, 'subject-eve', 'eve.issuer@example.test')));
  await twice.step('Ever ID: who is signed in now', sessionOf(twice));

  // Each refusal starts in a browser of its own: one network may start only 3 sign-ins in 10 seconds.
  const withIssuer = (attempt, subject, email, claims) => at.everId(attempt, subject, email, claims);
  const anotherIssuer = (attempt) => {
    const named = new URL(withIssuer(attempt, 'subject-mismatch', 'mismatch@example.test'), webOrigin + '/api/auth/');
    named.searchParams.set('iss', 'https://issuer.example.test');
    return named.pathname.slice('/api/auth/'.length) + named.search;
  };
  const refusals = [
    ['the person cancels at the issuer: its code and description go to the error address', (attempt) => 'callback/ever-id?' +
      new URLSearchParams({ error: 'access_denied', error_description: 'The person pressed Cancel.', state: at.stateOf(attempt) })],
    ['the return has no code', (attempt) => 'callback/ever-id?' + new URLSearchParams({ state: at.stateOf(attempt), iss: issuer.origin })],
    ['the return has a code the issuer never gave', (attempt) => 'callback/ever-id?' +
      new URLSearchParams({ code: 'c'.repeat(48), state: at.stateOf(attempt), iss: issuer.origin })],
    ['the return names another issuer', anotherIssuer],
    ['the issuer has not proven the address', (attempt) => withIssuer(attempt, 'subject-unproven', 'unproven@example.test', { email_verified: false })],
    ['the address belongs to a password account, which is not joined', (attempt) => withIssuer(attempt, 'subject-pia', pia.email)],
  ];
  for (const [index, [name, returning]] of refusals.entries()) {
    const browser = bench.browser('192.0.2.' + (140 + index));
    const attempt = await start(browser, 'Ever ID, ' + name + ': the start', 'ever-id');
    await browser.step('Ever ID, ' + name, auth(returning(attempt)));
  }
  const lost = bench.browser('192.0.2.105');
  await lost.step('Ever ID: a state nobody started', auth('callback/ever-id?code=' + 'c'.repeat(48) + '&state=UnknownStateOfThirtyTwoSignsAbcd'));
  await lost.step('Ever ID: no state', auth('callback/ever-id?code=' + 'c'.repeat(48)));
  await bench.browser('192.0.2.201').step('Ever ID: the state given twice', auth('callback/ever-id?code=' + 'c'.repeat(48) + '&state=a&state=b'));
  const elsewhere = await start(bench.browser('192.0.2.106'), 'Ever ID: a start in one browser', 'ever-id');
  await lost.step('Ever ID: its return in another browser', auth(at.everId(elsewhere, 'subject-elsewhere', 'elsewhere@example.test')));

  const slow = bench.browser('192.0.2.107');
  const fiveMinutes = await start(slow, 'Ever ID: a start, then 5 minutes and 1 second at the issuer', 'ever-id');
  const backLate = at.everId(fiveMinutes, 'subject-slow', 'slow@example.test');
  bench.later(5 * minute);
  await slow.step('Ever ID: the cookie of the attempt is gone after 5 minutes', auth(backLate));
  const keptCookie = (browser) => ({ cookie: 'pinler-id.state=' + browser.cookie('pinler-id.state') });
  const stillSent = await start(slow, 'Ever ID: a start, then 5 minutes and 1 second at the issuer, in a browser that keeps the cookie', 'ever-id');
  const sentCookie = keptCookie(slow);
  const backStill = at.everId(stillSent, 'subject-kept', 'kept@example.test');
  bench.later(5 * minute);
  await slow.step('Ever ID: after 5 minutes with the cookie still sent', { ...auth(backStill), headers: sentCookie });
  const tenMinutes = await start(slow, 'Ever ID: a start, then 10 minutes and 1 second at the issuer, the cookie kept', 'ever-id');
  const lateCookie = keptCookie(slow);
  const backLater = at.everId(tenMinutes, 'subject-slower', 'slower@example.test');
  bench.later(10 * minute);
  await slow.step('Ever ID: the attempt has ended after 10 minutes', { ...auth(backLater), headers: lateCookie });

  const google = bench.browser('192.0.2.111');
  const viaGoogle = await start(google, 'Google: the start', 'google');
  await google.step('Google: a new person with a proven address', auth(at.social(viaGoogle, 'google', 'g-1001', 'gina.google@example.test', true)));
  await google.step('Google: who is signed in', sessionOf(google));
  const cancelGoogle = await start(google, 'Google: a start the person cancels', 'google');
  await google.step('Google: the code of the provider goes to the error address', auth('callback/google?' +
    new URLSearchParams({ error: 'access_denied', state: at.stateOf(cancelGoogle) })));
  const googleTaken = await start(google, 'Google: a start with the address of a password account', 'google');
  await google.step('Google: the address of a password account is not joined to it', auth(at.social(googleTaken, 'google', 'g-1002', pia.email, true)));
  const github = bench.browser('192.0.2.112');
  const unprovenGithub = await start(github, 'GitHub: a start for an address it has not proven', 'github');
  await github.step('GitHub: an address the provider has not proven', auth(at.social(unprovenGithub, 'github', '2001', 'gus.github@example.test', false)));
  const noAddress = await start(github, 'GitHub: a start for a person without an address', 'github');
  await github.step('GitHub: no address', auth(at.social(noAddress, 'github', '2002', undefined, true)));
  const silent = bench.browser('192.0.2.119');
  const viaSilent = await start(silent, 'GitHub: a start while its profile does not answer', 'github');
  await withoutProfile('https://api.github.com/user', () =>
    silent.step('GitHub: the profile of the person answers 500', auth(at.social(viaSilent, 'github', '2006', 'gil.github@example.test', true))));
  const viaGithub = await start(github, 'GitHub: a start for a proven address', 'github');
  await github.step('GitHub: a new person with a proven address', auth(at.social(viaGithub, 'github', '2003', 'gus.github@example.test', true)));
  const facebook = bench.browser('192.0.2.113');
  const viaFacebook = await start(facebook, 'Facebook: the start', 'facebook');
  await facebook.step('Facebook: a new person whose address the provider does not prove', auth(at.social(viaFacebook, 'facebook', 'f-3001', 'fay.facebook@example.test', false)));
  await facebook.step('Facebook: who is signed in', sessionOf(facebook));
  const linkedin = bench.browser('192.0.2.114');
  const viaLinkedin = await start(linkedin, 'LinkedIn: the start', 'linkedin');
  await linkedin.step('LinkedIn: a new person with a proven address', auth(at.social(viaLinkedin, 'linkedin', 'l-4001', 'lin.linkedin@example.test', true)));

  const owner = bench.browser('192.0.2.115');
  const fresh = await start(owner, 'a person signs in by Ever ID to connect more methods', 'ever-id');
  await owner.step('they are back', auth(at.everId(fresh, 'subject-ola', 'ola.owner@example.test')));
  await bench.browser('192.0.2.116').step('connecting without a session', auth('link-social', { provider: 'google', callbackURL: '/settings', disableRedirect: true }));
  const sameAddress = await connect(owner, 'connecting Google: the start', 'google');
  await owner.step('Google with the same proven address is connected', auth(at.social(sameAddress, 'google', 'g-1003', 'ola.owner@example.test', true)));
  const otherAddress = await connect(owner, 'connecting GitHub: the start', 'github');
  await owner.step('GitHub with another address is refused', auth(at.social(otherAddress, 'github', '2004', 'someone.else@example.test', true)));
  const someoneElse = await connect(owner, 'connecting LinkedIn: the start', 'linkedin');
  await owner.step('a LinkedIn identity of another person is refused', auth(at.social(someoneElse, 'linkedin', 'l-4001', 'ola.owner@example.test', true)));
  const listed = await owner.step('the methods of the account, ordered by provider', auth('list-accounts'));
  const googleRow = listed.json.find((row) => row.providerId === 'google');
  await owner.step('removing a method without its id', auth('unlink-account', {}));
  await owner.step('removing a method nobody has', auth('unlink-account', { accountId: 'no-such-method' }));
  await owner.step('removing a method of 129 signs', auth('unlink-account', { accountId: 'm'.repeat(129) }));
  await owner.step('removing Google', auth('unlink-account', { accountId: googleRow.id }));
  await owner.step('the methods after the removal', auth('list-accounts'));
  const piaBrowser = bench.browser(pia.network);
  await piaBrowser.step('a password person signs in again', auth('sign-in/email', { email: pia.email, password: twelve }));
  const piaRows = await piaBrowser.step('their methods', auth('list-accounts'));
  await piaBrowser.step('a password is never removed here', auth('unlink-account', { accountId: piaRows.json[0].id }));
  bench.later(15 * minute);
  await owner.step('after 15 minutes the methods are still listed', auth('list-accounts'));
  await connect(owner, 'after 15 minutes connecting is refused', 'github');
  await owner.step('after 15 minutes removing is refused', auth('unlink-account', { accountId: googleRow.id }));
  const leaving = bench.browser('192.0.2.118');
  const leavingStart = await start(leaving, 'a person who will sign out on the way signs in by Ever ID', 'ever-id');
  await leaving.step('they are in', auth(at.everId(leavingStart, 'subject-lea', 'lea.leaving@example.test')));
  const linkStart = await connect(leaving, 'connecting GitHub: the start, before signing out', 'github');
  await leaving.step('they sign out while the provider is open', auth('sign-out', { disableRedirect: true }));
  await leaving.step('GitHub comes back after the sign-out', auth(at.social(linkStart, 'github', '2005', 'lea.leaving@example.test', true)));
  await owner.step('an Ever ID person signs out', auth('sign-out', { disableRedirect: true }));
  await google.step('a Google person signs out', auth('sign-out', { disableRedirect: true }));
  await issuer.close();
  const down = bench.browser('192.0.2.117');
  await start(down, 'Ever ID: a start while the issuer is down', 'ever-id');
  await twice.step('Ever ID: a sign-out while the issuer is down', auth('sign-out', { disableRedirect: true }));
}

async function sessionTimes(bench) {
  const sam = await bench.person('sam', { email: 'sam.sessions@example.test', name: 'Sam Sessions', password: twelve });
  const kept = bench.browser('192.0.2.121');
  await kept.step('sign-in with the password', auth('sign-in/email', { email: sam.email, password: twelve }));
  const token = kept.cookie('pinler-id.session_token');
  const short = bench.browser('192.0.2.122');
  await short.step('sign-in with remember me off', auth('sign-in/email', { email: sam.email, password: twelve, rememberMe: false }));
  const shortToken = short.cookie('pinler-id.session_token');
  bench.later(8 * hour - 3 * second);
  await kept.step('7 hours 59 minutes 59 seconds later the session lives', holding(token));
  await kept.step('at exactly 8 hours it still lives', holding(token));
  await kept.step('8 hours and 1 second later it has ended', holding(token));
  await short.step('then a session without remember me lives', holding(shortToken));
  bench.later(16 * hour - 3 * second);
  await short.step('23 hours 59 minutes 59 seconds later it lives', holding(shortToken));
  await short.step('at exactly 24 hours it still lives', holding(shortToken));
  await short.step('24 hours and 1 second later it has ended', holding(shortToken));
}

async function noMail(tools, social) {
  const { testIssuer } = await tools.old('apps/api/test/fixtures/account-identity.mjs');
  const issuer = await testIssuer();
  const origin = 'https://app.example.test';
  const settings = { PINLER_AUTH_URL: origin, PINLER_AUTH_EMAIL_PASSWORD: 'false', PINLER_AUTH_MAGIC_LINK: 'false',
    PINLER_EVER_ID_ISSUER: issuer.origin, PINLER_EVER_ID_CLIENT_ID: 'pinler', PINLER_EVER_ID_CLIENT_SECRET: 'fixture-client-secret',
    PINLER_AUTH_GITHUB_CLIENT_ID: 'fixture-github', PINLER_AUTH_GITHUB_CLIENT_SECRET: 'local-test-secret' };
  const names = { [issuer.origin]: 'issuer', [encodeURIComponent(issuer.origin)]: 'issuer, as part of an address' };
  const bench = await oldApi(tools, { settings, names });
  try {
    const at = standIns(bench, issuer, social, origin);
    const browser = bench.browser('192.0.2.81');
    await browser.step('the methods with Ever ID and GitHub', { path: '/v1/auth/methods' });
    await browser.step('a password sign-in with the method off', auth('sign-in/email', { email: 'off@example.test', password: twelve }));
    await browser.step('a sign-up with the method off', auth('sign-up/email', { name: 'Off', email: 'off@example.test', password: twelve }));
    await browser.step('a mail link with the method off', auth('sign-in/magic-link', { email: 'off@example.test', callbackURL: '/' }));
    await browser.step('opening a mail link with the method off', auth('magic-link/verify?token=' + 'u'.repeat(32) + '&callbackURL=%2F'));
    await browser.step('a reset with the method off', auth('request-password-reset', { email: 'off@example.test', redirectTo: '/reset-password' }));
    await browser.step('a new password with the method off', auth('reset-password', { token: 'x'.repeat(24), newPassword: twelve }));
    await browser.step('a provider that is not set up', auth('sign-in/social', { provider: 'google', callbackURL: '/', disableRedirect: true }));
    const attempt = await start(browser, 'Ever ID on an https address: the cookies carry __Secure-', 'ever-id');
    await browser.step('the person is back', auth(at.everId(attempt, 'subject-uma', 'uma.only@example.test')));
    const rows = await browser.step('with Ever ID alone and no mail link, it cannot be removed', auth('list-accounts'));
    await browser.step('removing the last method', auth('unlink-account', { accountId: rows.json[0].id }));
    const linking = await connect(browser, 'connecting GitHub: the start', 'github');
    await browser.step('GitHub is connected', auth(at.social(linking, 'github', '2101', 'uma.only@example.test', true)));
    await browser.step('with two methods, each can be removed', auth('list-accounts'));
    await browser.step('removing Ever ID', auth('unlink-account', { accountId: rows.json[0].id }));
    await browser.step('GitHub alone cannot be removed', auth('list-accounts'));
    await browser.step('the error page on an https address', auth('error'));
    return bench.file({ from: [...surfaceFiles, 'apps/api/test/linked-sign-in.test.mjs'] });
  } finally {
    await bench.close();
    await issuer.close();
  }
}

// An issuer that does not answer from the start: nothing listens on port 9 of this computer.
async function issuerDown(tools) {
  const settings = { PINLER_EVER_ID_ISSUER: 'http://127.0.0.1:9', PINLER_EVER_ID_CLIENT_ID: 'pinler',
    PINLER_EVER_ID_CLIENT_SECRET: 'fixture-client-secret' };
  const bench = await oldApi(tools, { settings });
  try {
    const browser = bench.browser('192.0.2.91');
    await browser.step('the methods while the issuer is down', { path: '/v1/auth/methods' });
    await start(browser, 'Ever ID: a start while the issuer has been down from the beginning', 'ever-id');
    await browser.step('a mail link still works', auth('sign-in/magic-link', { email: 'still@example.test', callbackURL: '/' }));
    return bench.file({ from: providerFiles });
  } finally {
    await bench.close();
  }
}

// The three mails as cases of one function: what the mail is for, the address and the link go in, the mail comes out.
// Each mail is one the old code sent in the steps, so a link holds the same mark as in those files.
async function mailCases(tools, ...files) {
  const mails = files.flatMap((text) => JSON.parse(text).steps.flatMap((step) => step.mails ?? []));
  const kinds = { 'Verify your Pinler email address': 'proof of the address', 'Reset your Pinler password': 'reset',
    'Sign in to Pinler': 'mail link' };
  const linkOf = (mail) => mail.text.split('\n').at(-1);
  const sent = (kind, to, link) => mails.find((mail) => kinds[mail.subject] === kind && mail.to === to && linkOf(mail) === link);
  const firstOf = (subject, to) => mails.find((mail) => mail.subject === subject && (!to || mail.to === to));
  const picked = [firstOf('Verify your Pinler email address'), firstOf('Reset your Pinler password'),
    firstOf('Sign in to Pinler', 'marie.link@example.test'), firstOf('Sign in to Pinler', 'Marie.Link@example.test')];
  const inputs = picked.map((mail) => [kinds[mail.subject], mail.to, linkOf(mail)]);
  await tools.cases('mails', ['apps/api/src/browser-auth.ts'], sent, inputs);
}

export default async function generate(tools) {
  const { testIssuer } = await tools.old('apps/api/test/fixtures/account-identity.mjs');
  const { socialIdentities } = await tools.old('apps/api/test/fixtures/social-identities.mjs');
  const restore = [];
  const social = socialIdentities({ after: (act) => restore.push(act) });
  try {
    const issuer = await testIssuer();
    const settings = { PINLER_API_KEYS: JSON.stringify({ operator: operatorKey }), PINLER_EVER_ID_ISSUER: issuer.origin,
      PINLER_EVER_ID_CLIENT_ID: 'pinler', PINLER_EVER_ID_CLIENT_SECRET: 'fixture-client-secret' };
    for (const provider of ['google', 'github', 'facebook', 'linkedin']) {
      settings['PINLER_AUTH_' + provider.toUpperCase() + '_CLIENT_ID'] = 'fixture-' + provider;
      settings['PINLER_AUTH_' + provider.toUpperCase() + '_CLIENT_SECRET'] = 'local-test-secret';
    }
    const names = { [issuer.origin]: 'issuer', [encodeURIComponent(issuer.origin)]: 'issuer, as part of an address' };
    const bench = await oldApi(tools, { settings, names });
    try {
      await surface(bench);
      tools.file('surface.json', bench.file({ from: surfaceFiles }));
      await limits(bench);
      tools.file('limits.json', bench.file({ from: surfaceFiles }));
      await mailLink(bench);
      const linkFile = bench.file({ from: mailLinkFiles });
      tools.file('mail-link.json', linkFile);
      await password(bench, tools.oldPackage('apps/api', 'better-auth/crypto').signJWT);
      const passwordFile = bench.file({ from: passwordFiles });
      tools.file('password.json', passwordFile);
      await mailCases(tools, linkFile, passwordFile);
      await providers(bench, issuer, social);
      tools.file('providers.json', bench.file({ from: providerFiles }));
      await sessionTimes(bench);
      tools.file('session-times.json', bench.file({ from: passwordFiles }));
      await mailDown(bench);
      tools.file('mail-down.json', bench.file({ from: passwordFiles }));
    } finally {
      await bench.close();
      await issuer.close();
    }
    tools.file('switched-off.json', await switchedOff(tools));
    tools.file('no-mail.json', await noMail(tools, social));
    tools.file('issuer-down.json', await issuerDown(tools));
  } finally {
    for (const act of restore) act();
  }
}
