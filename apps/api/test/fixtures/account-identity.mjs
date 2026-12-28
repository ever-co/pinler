import { createHash, generateKeyPairSync, randomBytes, sign } from 'node:crypto';
import { createServer } from 'node:http';
import { createServer as smtpServer } from 'node:net';
import { once } from 'node:events';
import assert from 'node:assert/strict';

export async function testIssuer() {
  const { publicKey, privateKey } = generateKeyPairSync('rsa', { modulusLength: 2048 });
  const jwk = { ...publicKey.export({ format: 'jwk' }), kid: 'test-key', alg: 'RS256', use: 'sig' };
  const grants = new Map();
  const issuedTokens = new Map();
  const registeredReturns = new Set();
  const logouts = [];
  const encode = value => Buffer.from(JSON.stringify(value)).toString('base64url');
  let origin;
  const server = createServer(async (req, res) => {
    const path = new URL(req.url, origin).pathname;
    res.setHeader('content-type', 'application/json');
    if (path === '/.well-known/openid-configuration') {
      return res.end(JSON.stringify({ issuer: origin, authorization_endpoint: origin + '/authorize', token_endpoint: origin + '/tokens',
        jwks_uri: origin + '/keys', end_session_endpoint: origin + '/logout', id_token_signing_alg_values_supported: ['RS256'],
        response_types_supported: ['code'], subject_types_supported: ['public'], code_challenge_methods_supported: ['S256'] }));
    }
    if (path === '/logout') {
      const params = new URL(req.url, origin).searchParams;
      const target = params.get('post_logout_redirect_uri');
      const hint = params.get('id_token_hint');
      const hasHint = params.has('id_token_hint');
      const registered = registeredReturns.has(target);
      const match = !!hint && issuedTokens.get(hint) === target;
      const client = params.get('client_id') === 'pinler';
      const accepted = registered && (hasHint ? match : client) && (!params.has('client_id') || client);
      logouts.push({ registered, hasHint, originalSignedHint: match, clientIdentified: client, accepted });
      if (!accepted) {
        res.writeHead(400);
        return res.end(JSON.stringify({ error: 'invalid_logout_request' }));
      }
      const destination = new URL(target);
      if (params.has('state')) destination.searchParams.set('state', params.get('state'));
      res.writeHead(302, { location: destination.href });
      return res.end();
    }
    if (path === '/keys') return res.end(JSON.stringify({ keys: [jwk] }));
    if (path === '/tokens') {
      let body = ''; for await (const chunk of req) body += chunk;
      const params = new URLSearchParams(body);
      const grant = grants.get(params.get('code'));
      grants.delete(params.get('code'));
      if (!grant || req.headers.authorization !== 'Basic ' + Buffer.from('pinler:fixture-client-secret').toString('base64') ||
          params.get('redirect_uri') !== grant.redirect ||
          createHash('sha256').update(params.get('code_verifier') || '').digest('base64url') !== grant.challenge) {
        res.statusCode = 400; return res.end(JSON.stringify({ error: 'invalid_grant' }));
      }
      const now = Math.floor(Date.now() / 1000);
      const data = encode({ kid: jwk.kid, alg: 'RS256' }) + '.' + encode({
        iss: origin, aud: 'pinler', sub: grant.subject, email: grant.email, email_verified: true, name: 'Researcher',
        nonce: grant.nonce, iat: now, exp: now + 120, ...grant.claims,
      });
      const token = data + '.' + sign('RSA-SHA256', Buffer.from(data), privateKey).toString('base64url');
      issuedTokens.set(token, grant.logoutReturn);
      return res.end(JSON.stringify({ access_token: 'local-test-access', token_type: 'Bearer',
        id_token: token, expires_in: 120 }));
    }
    res.writeHead(404); res.end();
  });
  server.listen(0, '127.0.0.1'); await once(server, 'listening');
  origin = 'http://127.0.0.1:' + server.address().port;
  return { origin, logouts, close: () => new Promise(done => server.close(done)),
    authorize(url, appOrigin, subject, email, claims) {
      const request = new URL(url);
      assert.equal(request.origin, origin); assert.equal(request.pathname, '/authorize');
      const p = request.searchParams;
      assert.equal(p.get('client_id'), 'pinler'); assert.equal(p.get('response_type'), 'code');
      assert.equal(p.get('code_challenge_method'), 'S256'); assert.ok(p.get('nonce'));
      const redirect = p.get('redirect_uri'); assert.equal(redirect, appOrigin + '/api/auth/callback/ever-id');
      const code = randomBytes(24).toString('hex');
      const logoutReturn = new URL('/', appOrigin).href;
      registeredReturns.add(logoutReturn);
      grants.set(code, { subject, email, claims, redirect, logoutReturn, nonce: p.get('nonce'), challenge: p.get('code_challenge') });
      return '/api/auth/callback/ever-id?' + new URLSearchParams({ code, state: p.get('state'), iss: origin });
    } };
}

export async function testMailbox() {
  const messages = [];
  const server = smtpServer(socket => {
    socket.setEncoding('utf8'); socket.write('220 localhost ESMTP\r\n');
    let buffer = '', data = null;
    socket.on('data', chunk => {
      buffer += chunk;
      while (buffer.includes('\r\n')) {
        const pos = buffer.indexOf('\r\n'), line = buffer.slice(0, pos); buffer = buffer.slice(pos + 2);
        if (data !== null) {
          if (line === '.') { messages.push(data.join('\n')); data = null; socket.write('250 queued\r\n'); }
          else data.push(line);
        } else if (line.startsWith('EHLO ')) socket.write('250-localhost\r\n250 8BITMIME\r\n');
        else if (line === 'DATA') { data = []; socket.write('354 send mail\r\n'); }
        else if (line === 'QUIT') socket.end('221 bye\r\n');
        else socket.write('250 ok\r\n');
      }
    });
  });
  server.listen(0, '127.0.0.1'); await once(server, 'listening');
  return { url: 'smtp://127.0.0.1:' + server.address().port, messages,
    latestPath(match) {
      const message = messages.at(-1) || '';
      const decoded = message.replace(/=\n/g, '').replace(/=([\da-f]{2})/gi, (_, hex) => String.fromCharCode(parseInt(hex, 16)));
      const url = new URL(decoded.match(/https?:\/\/[^\s<>]+/g)?.find(value => value.includes(match)));
      return url.pathname + url.search;
    },
    close: () => new Promise(done => server.close(done)) };
}
