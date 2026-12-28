import assert from 'node:assert/strict';
import { generateKeyPairSync, randomUUID, sign } from 'node:crypto';

const providers = {
  google: ['https://accounts.google.com/o/oauth2/v2/auth', 'https://oauth2.googleapis.com/token'],
  github: ['https://github.com/login/oauth/authorize', 'https://github.com/login/oauth/access_token'],
  linkedin: ['https://www.linkedin.com/oauth/v2/authorization', 'https://www.linkedin.com/oauth/v2/accessToken'],
  facebook: ['https://www.facebook.com/v24.0/dialog/oauth', 'https://graph.facebook.com/v24.0/oauth/access_token'],
};

// Replace only the network transport. Pinler and its auth library still perform the normal
// code exchange, profile validation, state handling, signed-token verification and persistence.
export function socialIdentities(t) {
  const original = globalThis.fetch;
  const grants = new Map(), tokens = new Map(), requests = new Set();
  const { privateKey, publicKey } = generateKeyPairSync('rsa', { modulusLength: 2048 });
  const key = { ...publicKey.export({ format: 'jwk' }), kid: 'social-test', alg: 'RS256', use: 'sig' };
  const encode = data => Buffer.from(JSON.stringify(data)).toString('base64url');
  t.after(() => { globalThis.fetch = original; });
  globalThis.fetch = async (input, init) => {
    const request = new Request(input, init);
    const url = new URL(request.url), endpoint = url.origin + url.pathname;
    if (['127.0.0.1', 'localhost'].includes(url.hostname)) return original(request);
    requests.add(endpoint);
    if (endpoint === 'https://accounts.google.com/.well-known/openid-configuration') return Response.json({
      issuer: 'https://accounts.google.com', authorization_endpoint: providers.google[0], token_endpoint: providers.google[1],
      jwks_uri: 'https://www.googleapis.com/oauth2/v3/certs', userinfo_endpoint: 'https://openidconnect.googleapis.com/v1/userinfo',
      id_token_signing_alg_values_supported: ['RS256'], code_challenge_methods_supported: ['S256'],
    });
    if (endpoint === 'https://www.googleapis.com/oauth2/v3/certs') return Response.json({ keys: [key] });
    const exchange = Object.entries(providers).find(([, paths]) => paths[1] === endpoint);
    if (exchange) {
      const params = new URLSearchParams(await request.text());
      const code = params.get('code'), grant = grants.get(code);
      assert.equal(grant?.provider, exchange[0]); grants.delete(code);
      assert.equal(params.get('redirect_uri'), grant.redirect);
      const token = randomUUID();
      tokens.set(token, grant);
      const result = { access_token: token, token_type: 'Bearer', expires_in: 600 };
      if (grant.provider === 'google') {
        const now = Math.floor(Date.now() / 1000);
        const payload = encode({ alg: 'RS256', kid: key.kid }) + '.' + encode({
          iss: 'https://accounts.google.com', aud: 'fixture-google', sub: grant.id, name: 'Analyst',
          iat: now, exp: now + 600, nonce: grant.nonce, email: grant.email, email_verified: grant.verified,
        });
        result.id_token = payload + '.' + sign('RSA-SHA256', Buffer.from(payload), privateKey).toString('base64url');
      }
      return Response.json(result);
    }
    const token = url.searchParams.get('input_token') || (request.headers.get('authorization') || '').replace(/^Bearer /i, '');
    const profile = tokens.get(token);
    assert.ok(profile, 'Expected a fixture access token at ' + endpoint);
    switch (endpoint) {
      case 'https://api.github.com/user':
        return Response.json({ id: Number(profile.id), login: 'analyst', name: 'Analyst', email: null, avatar_url: null });
      case 'https://api.github.com/user/emails':
        return Response.json([{ email: profile.email, primary: true, verified: profile.verified }]);
      case 'https://openidconnect.googleapis.com/v1/userinfo':
      case 'https://api.linkedin.com/v2/userinfo':
        return Response.json({ sub: profile.id, name: 'Analyst', email: profile.email, email_verified: profile.verified });
      case 'https://graph.facebook.com/debug_token':
        return Response.json({ data: { is_valid: true, app_id: 'fixture-facebook', user_id: profile.id } });
      case 'https://graph.facebook.com/me':
        return Response.json({ id: profile.id, name: 'Analyst', email: profile.email, picture: { data: { url: null } } });
      default:
        throw new Error('Unexpected identity transport destination: ' + endpoint);
    }
  };
  return { requests, authorize(url, origin, provider, id, email, verified = true) {
    const input = new URL(url), [expected] = providers[provider];
    assert.equal(input.origin + input.pathname, expected);
    const redirect = input.searchParams.get('redirect_uri');
    assert.equal(redirect, origin + '/api/auth/callback/' + provider);
    assert.equal(input.searchParams.get('client_id'), 'fixture-' + provider);
    if (provider === 'google') { assert.ok(input.searchParams.get('nonce')); assert.equal(input.searchParams.get('code_challenge_method'), 'S256'); }
    const code = randomUUID();
    grants.set(code, { provider, id, email, verified, redirect, nonce: input.searchParams.get('nonce') });
    return new URL(redirect).pathname + '?' + new URLSearchParams({ code, state: input.searchParams.get('state') });
  } };
}
