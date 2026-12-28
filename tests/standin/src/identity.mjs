// SPDX-License-Identifier: Apache-2.0
// Identity providers that sign a person in without asking: one OpenID Connect issuer, and four social ones at their real
// addresses. Codes work once, and a request a real provider would refuse is refused here too.
import { createHash, generateKeyPairSync, randomBytes, sign } from 'node:crypto';

const providerMembers = new Set(['issuer', 'clientId', 'clientSecret', 'person', 'refuses', 'down']);
const personMembers = new Set(['id', 'email', 'verified', 'name', 'claims', 'foreignKey']);
const tokenSeconds = 600;

const socialRoutes = {
  google: {
    'https://accounts.google.com/.well-known/openid-configuration': 'discovery',
    'https://accounts.google.com/o/oauth2/v2/auth': 'authorize',
    'https://oauth2.googleapis.com/token': 'token',
    'https://www.googleapis.com/oauth2/v3/certs': 'keys',
    'https://openidconnect.googleapis.com/v1/userinfo': 'profile',
  },
  github: {
    'https://github.com/login/oauth/authorize': 'authorize',
    'https://github.com/login/oauth/access_token': 'token',
    'https://api.github.com/user': 'profile',
    'https://api.github.com/user/emails': 'emails',
  },
  linkedin: {
    'https://www.linkedin.com/oauth/v2/authorization': 'authorize',
    'https://www.linkedin.com/oauth/v2/accessToken': 'token',
    'https://api.linkedin.com/v2/userinfo': 'profile',
  },
  facebook: {
    'https://www.facebook.com/dialog/oauth': 'authorize',
    'https://graph.facebook.com/oauth/access_token': 'token',
    'https://graph.facebook.com/debug_token': 'check',
    'https://graph.facebook.com/me': 'profile',
  },
};
const issuerRoutes = { '/.well-known/openid-configuration': 'discovery', '/authorize': 'authorize', '/tokens': 'token', '/keys': 'keys',
  '/userinfo': 'profile', '/logout': 'logout' };

const answer = (status, json, headers = {}) => ({ status, json, headers });
const refused = (error, description) => answer(400, { error, error_description: description });
const redirect = (address, parameters) => {
  const url = new URL(address);
  for (const [name, value] of Object.entries(parameters)) if (value !== null && value !== undefined) url.searchParams.set(name, value);
  return answer(302, {}, { location: url.href });
};

function refuseUnknown(value, allowed, where) {
  for (const member of Object.keys(value)) {
    if (!allowed.has(member)) throw new Error(where + ' has the unknown member "' + member + '".');
  }
}

function signingKey(kid) {
  const { privateKey, publicKey } = generateKeyPairSync('rsa', { modulusLength: 2048 });
  return { kid, privateKey, jwk: { ...publicKey.export({ format: 'jwk' }), kid, alg: 'RS256', use: 'sig' } };
}

const encode = (value) => Buffer.from(JSON.stringify(value)).toString('base64url');

function signedToken({ kid, privateKey }, claims) {
  const data = encode({ alg: 'RS256', kid, typ: 'JWT' }) + '.' + encode(claims);
  return data + '.' + sign('RSA-SHA256', Buffer.from(data), privateKey).toString('base64url');
}

const isOpenId = (provider) => provider.issuer !== null;

function newProvider(name, settings) {
  const where = 'The identity provider "' + name + '"';
  refuseUnknown(settings, providerMembers, where);
  const social = Object.hasOwn(socialRoutes, name);
  if (social && settings.issuer) throw new Error(where + ' has an address of its own and takes no issuer.');
  if (!social && !settings.issuer) throw new Error(where + ' needs an issuer.');
  if (!settings.clientId || !settings.clientSecret) throw new Error(where + ' needs clientId and clientSecret.');
  const issuer = name === 'google' ? 'https://accounts.google.com' : settings.issuer ?? null;
  const provider = { name, issuer, clientId: settings.clientId, clientSecret: settings.clientSecret, key: signingKey(name), otherKey: null,
    grants: new Map(), people: new Map(), logoutReturns: new Set(), identityTokens: new Map() };
  return change(provider, settings);
}

// Who is signed in at the provider, whether that person says no, and whether the provider answers at all.
function change(provider, { person, refuses, down }) {
  if (person) {
    refuseUnknown(person, personMembers, 'The person at "' + provider.name + '"');
    provider.person = { verified: true, name: 'Analyst', claims: {}, foreignKey: false, ...person };
  }
  provider.refuses = refuses ?? provider.refuses ?? false;
  provider.down = down ?? provider.down ?? false;
  return provider;
}

// An issuer that starts with a slash is part of the stand-in itself, as an address in an exchange file is. A slash alone
// is the origin of the stand-in, for a program that takes nothing but an origin.
function issuerOf(provider, own) {
  if (!provider.issuer?.startsWith('/')) return provider.issuer;
  return provider.issuer === '/' ? own : own + provider.issuer;
}

function roleOf(provider, url, own) {
  const address = url.origin + url.pathname;
  const social = socialRoutes[provider.name];
  // One provider writes the version of its interface in front of the path.
  if (social) return social[address] ?? social[url.origin + url.pathname.replace(/^\/v\d+\.\d+(?=\/)/, '')] ?? null;
  const issuer = issuerOf(provider, own);
  if (!address.startsWith(issuer)) return null;
  return issuerRoutes[address.slice(issuer.length)] ?? null;
}

function discovery(provider, { own }) {
  const issuer = issuerOf(provider, own);
  const routes = provider.name === 'google' ? socialRoutes.google
    : Object.fromEntries(Object.entries(issuerRoutes).map(([path, role]) => [issuer + path, role]));
  const at = (role) => Object.keys(routes).find((address) => routes[address] === role);
  return answer(200, { issuer, authorization_endpoint: at('authorize'), token_endpoint: at('token'), jwks_uri: at('keys'),
    userinfo_endpoint: at('profile'), end_session_endpoint: at('logout'), id_token_signing_alg_values_supported: ['RS256'],
    response_types_supported: ['code'], subject_types_supported: ['public'], code_challenge_methods_supported: ['S256'] });
}

function authorize(provider, { url, own }) {
  const asked = Object.fromEntries(url.searchParams);
  if (asked.client_id !== provider.clientId) return refused('unauthorized_client', 'The client is not known here.');
  if (asked.response_type !== 'code') return refused('unsupported_response_type', 'Ask for a code.');
  if (!URL.canParse(asked.redirect_uri ?? '')) return refused('invalid_request', 'The address to return to is missing.');
  const proven = asked.nonce && asked.code_challenge && asked.code_challenge_method === 'S256';
  if (isOpenId(provider) && !proven) return refused('invalid_request', 'A nonce and an S256 code challenge are needed.');
  const { redirect_uri: address, state } = asked;
  if (provider.refuses) return redirect(address, { error: 'access_denied', state });
  if (!provider.person) return refused('login_required', 'The exchange file names no person for "' + provider.name + '".');
  const code = randomBytes(24).toString('hex');
  provider.grants.set(code, { address, challenge: asked.code_challenge ?? null, nonce: asked.nonce ?? null, person: provider.person });
  provider.logoutReturns.add(new URL('/', address).href);
  const iss = provider.name === 'google' || !isOpenId(provider) ? null : issuerOf(provider, own);
  return redirect(address, { code, state, iss });
}

function clientOf(headers, sent) {
  const [, basic] = /^Basic (.+)$/i.exec(headers.authorization ?? '') ?? [];
  if (!basic) return { id: sent.client_id, secret: sent.client_secret };
  const [id, secret] = Buffer.from(basic, 'base64').toString('utf8').split(':').map(decodeURIComponent);
  return { id, secret };
}

function grantFor(provider, sent) {
  const grant = provider.grants.get(sent.code);
  provider.grants.delete(sent.code);
  if (!grant || sent.redirect_uri !== grant.address) return null;
  const verifier = createHash('sha256').update(sent.code_verifier ?? '').digest('base64url');
  if (grant.challenge && grant.challenge !== verifier) return null;
  return grant;
}

function identityToken(provider, grant, own) {
  const { id, email, verified, name, claims, foreignKey } = grant.person;
  const now = Math.floor(Date.now() / 1000);
  provider.otherKey ??= foreignKey ? signingKey(provider.name) : null;
  const token = signedToken(foreignKey ? provider.otherKey : provider.key, { iss: issuerOf(provider, own), aud: provider.clientId, sub: id,
    email, email_verified: verified, name, nonce: grant.nonce, iat: now, exp: now + tokenSeconds, ...claims });
  provider.identityTokens.set(token, new URL('/', grant.address).href);
  return token;
}

function token(provider, { url, headers, body, own }) {
  const sent = { ...Object.fromEntries(url.searchParams), ...Object.fromEntries(new URLSearchParams(body)) };
  const client = clientOf(headers, sent);
  const known = client.id === provider.clientId && client.secret === provider.clientSecret;
  if (!known) return answer(401, { error: 'invalid_client' });
  const grant = grantFor(provider, sent);
  // One provider says no with a status that says yes.
  if (!grant && provider.name === 'github') return answer(200, { error: 'bad_verification_code' });
  if (!grant) return refused('invalid_grant', 'The code is unknown, used, or for another request.');
  const accessToken = randomBytes(24).toString('hex');
  provider.people.set(accessToken, grant.person);
  const granted = { access_token: accessToken, token_type: 'Bearer', expires_in: tokenSeconds };
  if (!isOpenId(provider)) return answer(200, granted);
  return answer(200, { ...granted, id_token: identityToken(provider, grant, own) });
}

function personBehind(provider, { url, headers }) {
  const [, bearer] = /^(?:Bearer|token) (.+)$/i.exec(headers.authorization ?? '') ?? [];
  return provider.people.get(url.searchParams.get('input_token') ?? url.searchParams.get('access_token') ?? bearer) ?? null;
}

function profile(provider, request) {
  const { id, email, verified, name } = personBehind(provider, request);
  if (provider.name === 'github') return answer(200, { id: Number(id), login: name.toLowerCase(), name, email: null, avatar_url: null });
  if (provider.name === 'facebook') return answer(200, { id, name, email, picture: { data: { url: null } } });
  return answer(200, { sub: id, name, email, email_verified: verified });
}

function emails(provider, request) {
  const { email, verified } = personBehind(provider, request);
  return answer(200, [{ email, primary: true, verified }]);
}

function check(provider, request) {
  return answer(200, { data: { is_valid: true, app_id: provider.clientId, user_id: personBehind(provider, request).id } });
}

// Signing out returns only to an address this provider has sent somebody to, and only with a token or the client named.
function logout(provider, { url }) {
  const { post_logout_redirect_uri: target, id_token_hint: hint, client_id: client, state } = Object.fromEntries(url.searchParams);
  const fromHere = hint === undefined ? client === provider.clientId : provider.identityTokens.get(hint) === target;
  const named = client === undefined || client === provider.clientId;
  const accepted = provider.logoutReturns.has(target) && fromHere && named;
  if (!accepted) return refused('invalid_logout_request', 'The address to return to does not belong to this sign-in.');
  return redirect(target, { state });
}

const roles = { discovery, authorize, token, logout, profile, emails, check, keys: (provider) => answer(200, { keys: [provider.key.jwk] }) };
const needsPerson = new Set(['profile', 'emails', 'check']);

export class IdentityProviders {
  providers = new Map();

  add(document) {
    for (const [name, settings] of Object.entries(document)) this.providers.set(name, newProvider(name, settings));
  }

  change(name, settings) {
    const provider = this.providers.get(name);
    if (!provider) throw new Error('The exchange files name no identity provider "' + name + '".');
    refuseUnknown(settings, new Set(['person', 'refuses', 'down']), 'The change of "' + name + '"');
    change(provider, settings);
  }

  // Null for an address that is no provider's. A token nobody got here can belong to the code host, which shares addresses.
  take({ method, url: address, headers, body, own }) {
    const url = new URL(address);
    const request = { method, url, headers, body, own };
    for (const provider of this.providers.values()) {
      const role = roleOf(provider, url, own);
      if (!role) continue;
      if (provider.down) return answer(503, { error: 'temporarily_unavailable' });
      const unknownPerson = needsPerson.has(role) && !personBehind(provider, request);
      if (unknownPerson && provider.name === 'github') return null;
      if (unknownPerson) return answer(401, { error: 'invalid_token' });
      return roles[role](provider, request);
    }
    return null;
  }
}
