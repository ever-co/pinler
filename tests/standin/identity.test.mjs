// SPDX-License-Identifier: Apache-2.0
import assert from 'node:assert/strict';
import { createHash, createPublicKey, randomBytes, verify } from 'node:crypto';
import test from 'node:test';
import { addressHeader, startStandIn } from './src/server.mjs';

const returnTo = 'http://127.0.0.1:24311/api/auth/callback/test';
const person = { id: '1001', email: 'analyst@example.com', name: 'Analyst' };
const client = { clientId: 'pinler', clientSecret: 'made-up-secret' };
const authorizeAt = {
  google: 'https://accounts.google.com/o/oauth2/v2/auth',
  github: 'https://github.com/login/oauth/authorize',
  linkedin: 'https://www.linkedin.com/oauth/v2/authorization',
  facebook: 'https://www.facebook.com/v24.0/dialog/oauth',
  'ever-id': 'https://id.example.com/authorize',
};
const tokenAt = {
  google: 'https://oauth2.googleapis.com/token',
  github: 'https://github.com/login/oauth/access_token',
  linkedin: 'https://www.linkedin.com/oauth/v2/accessToken',
  facebook: 'https://graph.facebook.com/v24.0/oauth/access_token',
  'ever-id': 'https://id.example.com/tokens',
};
const settingsOf = (name) => (name === 'ever-id' ? { ...client, issuer: 'https://id.example.com', person } : { ...client, person });

async function withProvider(name, use, settings = {}, rest = {}) {
  const standIn = await startStandIn();
  const call = (url, { headers, ...init } = {}) =>
    fetch(standIn.origin, { redirect: 'manual', ...init, headers: { ...headers, [addressHeader]: url } });
  const changeTo = (change) => fetch(standIn.origin + '/_standin/identity/' + name, { method: 'POST', body: JSON.stringify(change) });
  try {
    standIn.book.add({ identity: { [name]: { ...settingsOf(name), ...settings } }, ...rest }, '.');
    await use({ standIn, call, changeTo });
  } finally {
    await standIn.close();
  }
}

const verifier = randomBytes(32).toString('base64url');
const proof = { code_challenge: createHash('sha256').update(verifier).digest('base64url'), code_challenge_method: 'S256', nonce: 'once' };

async function askForCode(call, name, change = {}) {
  const asked = { client_id: client.clientId, response_type: 'code', redirect_uri: returnTo, state: 'kept', ...proof, ...change };
  const response = await call(authorizeAt[name] + '?' + new URLSearchParams(Object.entries(asked).filter(([, value]) => value !== null)));
  const location = response.headers.get('location');
  return { status: response.status, returned: location && Object.fromEntries(new URL(location).searchParams), body: await response.json() };
}

async function exchangeCode(call, name, code, change = {}) {
  const sent = { grant_type: 'authorization_code', code, redirect_uri: returnTo, client_id: client.clientId,
    client_secret: client.clientSecret, code_verifier: verifier, ...change };
  const response = await call(tokenAt[name], { method: 'POST', body: new URLSearchParams(sent).toString() });
  return { status: response.status, body: await response.json() };
}

async function signIn(call, name) {
  const { returned } = await askForCode(call, name);
  return (await exchangeCode(call, name, returned.code)).body;
}

const bearer = ({ access_token: token }) => ({ headers: { authorization: 'Bearer ' + token } });
const readToken = (token) => JSON.parse(Buffer.from(token.split('.')[1], 'base64url').toString('utf8'));

async function isSignedByProvider(call, token, keysAt) {
  const { keys: [jwk] } = await (await call(keysAt)).json();
  const [header, claims, signature] = token.split('.');
  return verify('RSA-SHA256', Buffer.from(header + '.' + claims), createPublicKey({ key: jwk, format: 'jwk' }), Buffer.from(signature, 'base64url'));
}

for (const name of ['google', 'ever-id']) {
  test(name + ' finds its addresses, returns with a code and signs who came', async () => {
    const origin = name === 'google' ? 'https://accounts.google.com' : 'https://id.example.com';
    await withProvider(name, async ({ call }) => {
      const found = await (await call(origin + '/.well-known/openid-configuration')).json();
      assert.equal(found.issuer, origin);
      assert.deepEqual([found.authorization_endpoint, found.token_endpoint], [authorizeAt[name], tokenAt[name]]);
      const { returned } = await askForCode(call, name);
      assert.equal(returned.state, 'kept');
      const { body } = await exchangeCode(call, name, returned.code);
      const { iss, aud, sub, email, email_verified: verified, nonce } = readToken(body.id_token);
      assert.deepEqual({ iss, aud, sub, email, verified, nonce },
        { iss: origin, aud: 'pinler', sub: '1001', email: person.email, verified: true, nonce: 'once' });
      assert.equal(await isSignedByProvider(call, body.id_token, found.jwks_uri), true);
      const profile = await (await call(found.userinfo_endpoint, bearer(body))).json();
      assert.equal(profile.email, person.email);
    });
  });
}

test('the social providers describe the person each in its own form', async () => {
  const profiles = {
    github: ['https://api.github.com/user', { id: 1001, login: 'analyst', name: 'Analyst', email: null, avatar_url: null }],
    linkedin: ['https://api.linkedin.com/v2/userinfo', { sub: '1001', name: 'Analyst', email: person.email, email_verified: true }],
    facebook: ['https://graph.facebook.com/v24.0/me?fields=id,name,email',
      { id: '1001', name: 'Analyst', email: person.email, picture: { data: { url: null } } }],
  };
  for (const [name, [address, expected]] of Object.entries(profiles)) {
    await withProvider(name, async ({ call }) => {
      const granted = await signIn(call, name);
      assert.equal(granted.id_token, undefined);
      assert.deepEqual(await (await call(address, bearer(granted))).json(), expected);
    });
  }
});

test('an address that is not confirmed says so', async () => {
  await withProvider('github', async ({ call }) => {
    const granted = await signIn(call, 'github');
    const list = await (await call('https://api.github.com/user/emails', bearer(granted))).json();
    assert.deepEqual(list, [{ email: person.email, primary: true, verified: false }]);
  }, { person: { ...person, verified: false } });
});

test('a code works once, for its address, with its proof and from its client', async () => {
  await withProvider('ever-id', async ({ call }) => {
    const attempt = async (change) => {
      const { returned } = await askForCode(call, 'ever-id');
      const { status, body } = await exchangeCode(call, 'ever-id', returned.code, change);
      return [status, body.error];
    };
    assert.deepEqual(await attempt({}), [200, undefined]);
    assert.deepEqual(await attempt({ redirect_uri: returnTo + '/other' }), [400, 'invalid_grant']);
    assert.deepEqual(await attempt({ code_verifier: 'another' }), [400, 'invalid_grant']);
    assert.deepEqual(await attempt({ client_secret: 'another' }), [401, 'invalid_client']);
    const { returned } = await askForCode(call, 'ever-id');
    await exchangeCode(call, 'ever-id', returned.code);
    assert.equal((await exchangeCode(call, 'ever-id', returned.code)).body.error, 'invalid_grant');
  });
});

test('a client can name itself in a header', async () => {
  await withProvider('ever-id', async ({ call }) => {
    const { returned } = await askForCode(call, 'ever-id');
    const authorization = 'Basic ' + Buffer.from(client.clientId + ':' + client.clientSecret).toString('base64');
    const body = new URLSearchParams({ code: returned.code, redirect_uri: returnTo, code_verifier: verifier }).toString();
    assert.equal((await call(tokenAt['ever-id'], { method: 'POST', headers: { authorization }, body })).status, 200);
  });
});

test('a sign-in without a nonce, a proof or a known client is refused', async () => {
  await withProvider('ever-id', async ({ call }) => {
    for (const change of [{ nonce: null }, { code_challenge: null }, { code_challenge_method: 'plain' }, { client_id: 'other' },
      { response_type: 'token' }, { redirect_uri: null }]) {
      const { status, returned } = await askForCode(call, 'ever-id', change);
      assert.deepEqual([status, returned], [400, null], JSON.stringify(change));
    }
  });
});

test('claims can be wrong and a token can be signed by somebody else', async () => {
  await withProvider('ever-id', async ({ call }) => {
    const { id_token: token } = await signIn(call, 'ever-id');
    assert.equal(readToken(token).aud, 'another-client');
    assert.equal(await isSignedByProvider(call, token, 'https://id.example.com/keys'), false);
  }, { person: { ...person, claims: { aud: 'another-client' }, foreignKey: true } });
});

test('a test changes who signs in, whether they agree and whether the provider answers', async () => {
  await withProvider('google', async ({ call, changeTo }) => {
    await changeTo({ person: { id: '2002', email: 'second@example.com' } });
    assert.equal(readToken((await signIn(call, 'google')).id_token).sub, '2002');
    await changeTo({ refuses: true });
    assert.deepEqual((await askForCode(call, 'google')).returned, { error: 'access_denied', state: 'kept' });
    await changeTo({ refuses: false, down: true });
    assert.equal((await askForCode(call, 'google')).status, 503);
    await changeTo({ down: false });
    assert.ok((await askForCode(call, 'google')).returned.code);
    assert.equal((await changeTo({ persons: [] })).status, 500);
  });
});

test('signing out returns only where somebody signed in from', async () => {
  await withProvider('ever-id', async ({ call }) => {
    const { id_token: hint } = await signIn(call, 'ever-id');
    const leave = async (asked) => {
      const response = await call('https://id.example.com/logout?' + new URLSearchParams({ post_logout_redirect_uri: 'http://127.0.0.1:24311/', ...asked }));
      return [response.status, response.headers.get('location')];
    };
    assert.deepEqual(await leave({ id_token_hint: hint, state: 'bye' }), [302, 'http://127.0.0.1:24311/?state=bye']);
    assert.deepEqual(await leave({ client_id: 'pinler' }), [302, 'http://127.0.0.1:24311/']);
    assert.deepEqual(await leave({}), [400, null]);
    assert.deepEqual(await leave({ id_token_hint: 'made up' }), [400, null]);
    assert.deepEqual(await leave({ id_token_hint: hint, client_id: 'other' }), [400, null]);
    assert.deepEqual(await leave({ client_id: 'pinler', post_logout_redirect_uri: 'https://elsewhere.example.com/' }), [400, null]);
  });
});

for (const [issuer, path] of [['/', ''], ['/id', '/id']]) {
  test('an issuer can stand at the address of the stand-in itself, as ' + issuer, async () => {
    await withProvider('ever-id', async ({ standIn }) => {
      const found = await (await fetch(standIn.origin + path + '/.well-known/openid-configuration')).json();
      assert.equal(found.issuer, standIn.origin + path);
      assert.equal(found.token_endpoint, standIn.origin + path + '/tokens');
    }, { issuer });
  });
}

test('an issuer can be the stand-in itself, for a program that takes an origin only', async () => {
  await withProvider('ever-id', async ({ standIn }) => {
    const found = await (await fetch(standIn.origin + '/.well-known/openid-configuration')).json();
    assert.equal(found.issuer, standIn.origin);
    assert.equal(found.token_endpoint, standIn.origin + '/tokens');
  }, { issuer: '/' });
});

test('a token the provider did not give belongs to the code host', async () => {
  await withProvider('github', async ({ call, standIn }) => {
    const response = await call('https://api.github.com/repos/acme/list', { headers: { authorization: 'Bearer made-up' } });
    assert.equal(response.status, 200);
    await call('https://api.github.com/user', { headers: { authorization: 'Bearer made-up' } });
    assert.equal(standIn.received.some(({ exchange }) => exchange === 'identity provider'), false);
  }, {}, { codeHost: { origin: 'https://api.github.com', login: 'maker', repositories: { 'acme/list': { files: { 'README.md': '# List' } } } } });
});

test('a provider that is described wrongly is refused with its name', async () => {
  const standIn = await startStandIn();
  try {
    const add = (identity) => () => standIn.book.add({ identity }, '.');
    assert.throws(add({ 'ever-id': client }), /"ever-id" needs an issuer/);
    assert.throws(add({ google: { ...client, issuer: 'https://a.example.com' } }), /takes no issuer/);
    assert.throws(add({ google: { clientId: 'a' } }), /needs clientId and clientSecret/);
    assert.throws(add({ google: { ...client, secret: 'a' } }), /unknown member "secret"/);
    assert.throws(add({ google: { ...client, person: { mail: 'a' } } }), /unknown member "mail"/);
  } finally {
    await standIn.close();
  }
});
