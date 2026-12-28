// SPDX-License-Identifier: Apache-2.0
// What the recorder says to the old tool server beside the tools: requests at its door, messages of the protocol,
// answers of the API passed on to a client, and signed tokens.
import { createRequire } from 'node:module';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { revision, usualHeaders } from './old-server.mjs';

const withKey = (caller = 'operator') => ({ ...usualHeaders, authorization: 'Bearer ' + caller });
const without = (headers, name) => Object.fromEntries(Object.entries(headers).filter(([key]) => key !== name));
const message = (method, params, more = { id: 1 }) => JSON.stringify({ jsonrpc: '2.0', ...more, method, params });
const ping = message('ping');
const client = { capabilities: {}, clientInfo: { name: 'recorder', version: '1.0.0' } };
const trustedOrigin = 'https://agent.example.com';
export const trustedOrigins = { PINLER_MCP_ORIGINS: 'https://other.example.com, ' + trustedOrigin };

/** The door without a list of trusted origins. */
export const doorCases = [
  { name: 'health', request: { method: 'GET', path: '/health' } },
  { name: 'health, headers only', request: { method: 'HEAD', path: '/health' } },
  { name: 'health, another method', request: { method: 'POST', path: '/health', headers: usualHeaders, body: '{}' } },
  { name: 'an unknown path', request: { method: 'GET', path: '/nothing' } },
  { name: 'the root', request: { method: 'GET', path: '/' } },
  { name: 'the path with a slash at its end', request: { path: '/mcp/', headers: withKey(), body: ping } },
  { name: 'the path in capitals', request: { path: '/MCP', headers: withKey(), body: ping } },
  ...['GET', 'DELETE', 'PUT', 'PATCH', 'HEAD', 'OPTIONS'].map((method) =>
    ({ name: 'method ' + method, request: { method, path: '/mcp', headers: withKey() } })),
  { name: 'no credential', request: { headers: usualHeaders, body: ping } },
  { name: 'another scheme', request: { headers: { ...usualHeaders, authorization: 'Basic b3BlcmF0b3I=' }, body: ping } },
  { name: 'the scheme in small letters', request: { headers: { ...usualHeaders, authorization: 'bearer operator' }, body: ping } },
  { name: 'a key with two dots', request: { headers: withKey('one.two.three'), body: ping } },
  { name: 'the key is refused', check: { status: 401, body: {} }, request: { headers: withKey(), body: ping } },
  { name: 'the key may do nothing', check: { status: 403, body: {} }, request: { headers: withKey(), body: ping } },
  { name: 'too many requests of the key', check: { status: 429, headers: { 'retry-after': '7' }, body: {} }, request: { headers: withKey(), body: ping } },
  { name: 'the API fails', check: { status: 500, body: {} }, request: { headers: withKey(), body: ping } },
  { name: 'the API sends elsewhere', check: { status: 302, headers: { location: '/elsewhere' }, body: {} }, request: { headers: withKey(), body: ping } },
  { name: 'the API closes the connection', check: 'closed', request: { headers: withKey(), body: ping } },
  { name: 'the API never answers', check: 'never', request: { headers: withKey(), body: ping } },
  { name: 'an unknown scope', check: { status: 200, headers: { 'x-pinler-integration-scope': 'write' }, body: [] }, request: { headers: withKey(), body: ping } },
  { name: 'an unknown scope and a refused key', check: { status: 401, headers: { 'x-pinler-integration-scope': 'write' }, body: {} }, request: { headers: withKey(), body: ping } },
  { name: 'an origin', request: { headers: { ...withKey(), origin: trustedOrigin }, body: ping } },
  { name: 'an origin and no credential', request: { headers: { ...usualHeaders, origin: trustedOrigin }, body: ping } },
  { name: 'a body that is no JSON', request: { headers: withKey(), body: '{"jsonrpc":' } },
  { name: 'no JSON, no credential and an origin', request: { headers: { ...usualHeaders, origin: trustedOrigin }, body: '{"jsonrpc":' } },
  { name: 'a text as the body', request: { headers: withKey(), body: '"ping"' } },
  { name: 'no body', request: { headers: withKey() } },
  { name: 'an empty object', request: { headers: withKey(), body: '{}' } },
  { name: 'a body of 2 MB', shown: 'a ping with 2 MB of spaces', request: { headers: withKey(), body: ping.padEnd(2 * 1024 * 1024, ' ') } },
  { name: 'a body over 2 MB', shown: 'a ping with 2 MB and one space', request: { headers: withKey(), body: ping.padEnd(2 * 1024 * 1024 + 1, ' ') } },
  { name: 'another content type', request: { headers: { ...withKey(), 'content-type': 'text/plain' }, body: ping } },
  { name: 'a content type with a character set', request: { headers: { ...withKey(), 'content-type': 'application/json; charset=utf-8' }, body: ping } },
  { name: 'JSON under another name', request: { headers: { ...withKey(), 'content-type': 'application/vnd.example+json' }, body: ping } },
  { name: 'accepts JSON only', request: { headers: { ...withKey(), accept: 'application/json' }, body: ping } },
  { name: 'accepts the event stream only', request: { headers: { ...withKey(), accept: 'text/event-stream' }, body: ping } },
  { name: 'accepts anything', request: { headers: { ...withKey(), accept: '*/*' }, body: ping } },
  { name: 'accepts both with weights', request: { headers: { ...withKey(), accept: 'text/event-stream;q=0.5, application/json;q=0.9' }, body: ping } },
];

/** The door with two trusted origins. */
export const originCases = [
  { name: 'a trusted origin', request: { headers: { ...withKey(), origin: trustedOrigin }, body: ping } },
  { name: 'a trusted origin in capitals', request: { headers: { ...withKey(), origin: trustedOrigin.toUpperCase() }, body: ping } },
  { name: 'a trusted origin with a port', request: { headers: { ...withKey(), origin: trustedOrigin + ':443' }, body: ping } },
  { name: 'another origin', request: { headers: { ...withKey(), origin: 'https://elsewhere.example.com' }, body: ping } },
  { name: 'the origin null', request: { headers: { ...withKey(), origin: 'null' }, body: ping } },
  { name: 'a question before a request from a browser', request: { method: 'OPTIONS', headers: { origin: trustedOrigin, 'access-control-request-method': 'POST' } } },
];

const revisions = ['2024-10-07', '2024-11-05', '2025-03-26', '2025-06-18', '2025-11-25', '2026-07-28', '1999-01-01'];
const inRevision = (version) => ({ ...withKey(), 'mcp-protocol-version': version });
const toolCall = (name, input, more) => message('tools/call', { name, arguments: input, ...more });

export const protocolCases = [
  ...revisions.map((version) => ({ name: 'handshake ' + version, request: { headers: without(withKey(), 'mcp-protocol-version'),
    body: message('initialize', { protocolVersion: version, ...client }) } })),
  { name: 'handshake with the revision in the header', request: { headers: withKey(), body: message('initialize', { protocolVersion: revision, ...client }) } },
  { name: 'handshake without a revision', request: { headers: withKey(), body: message('initialize', client) } },
  { name: 'handshake without the client', request: { headers: withKey(), body: message('initialize', { protocolVersion: revision }) } },
  { name: 'handshake of a limited key', request: { headers: withKey('read'), body: message('initialize', { protocolVersion: revision, ...client }) } },
  ...revisions.map((version) => ({ name: 'a list in revision ' + version, request: { headers: inRevision(version), body: message('tools/list') } })),
  { name: 'a list without a revision', request: { headers: without(withKey(), 'mcp-protocol-version'), body: message('tools/list') } },
  { name: 'a list with the key to read', request: { headers: withKey('read'), body: message('tools/list') } },
  { name: 'a list with the key for research', request: { headers: withKey('research'), body: message('tools/list') } },
  { name: 'a list from a place', request: { headers: withKey(), body: message('tools/list', { cursor: 'next' }) } },
  { name: 'ping', request: { headers: withKey(), body: ping } },
  { name: 'a text as the number of the message', request: { headers: withKey(), body: message('ping', undefined, { id: 'first' }) } },
  { name: 'null as the number of the message', request: { headers: withKey(), body: message('ping', undefined, { id: null }) } },
  { name: 'the first notification', request: { headers: withKey(), body: message('notifications/initialized', undefined, {}) } },
  { name: 'an unknown notification', request: { headers: withKey(), body: message('notifications/unknown', undefined, {}) } },
  { name: 'a message taken back', request: { headers: withKey(), body: message('notifications/cancelled', { requestId: 1 }, {}) } },
  { name: 'an answer from the client', request: { headers: withKey(), body: JSON.stringify({ jsonrpc: '2.0', id: 1, result: {} }) } },
  { name: 'another version of the envelope', request: { headers: withKey(), body: JSON.stringify({ jsonrpc: '1.0', id: 1, method: 'ping' }) } },
  ...['server/discover', 'resources/list', 'resources/templates/list', 'prompts/list', 'completion/complete', 'logging/setLevel', 'tasks/list', 'nothing'].map((method) =>
    ({ name: 'method ' + method, request: { headers: withKey(), body: message(method, {}) } })),
  { name: 'two messages', request: { headers: withKey(), body: '[' + ping + ',' + message('ping', undefined, { id: 2 }) + ']' } },
  { name: 'a message and a notification', request: { headers: withKey(), body: '[' + message('notifications/initialized', undefined, {}) + ',' + ping + ']' } },
  { name: 'two notifications', request: { headers: withKey(), body: '[' + [1, 2].map(() => message('notifications/initialized', undefined, {})).join(',') + ']' } },
  { name: 'a handshake beside a message', request: { headers: withKey(), body: '[' + message('initialize', { protocolVersion: revision, ...client }) + ',' + ping + ']' } },
  { name: 'two messages with one number', request: { headers: withKey(), body: '[' + ping + ',' + ping + ']' } },
  { name: 'a list of nothing', request: { headers: withKey(), body: '[]' } },
  { name: 'two tools at once', request: { headers: withKey(), body: '[' + toolCall('list_projects', {}) + ',' + message('tools/call', { name: 'get_usage', arguments: {} }, { id: 2 }) + ']' } },
  { name: 'an unknown tool', request: { headers: withKey(), body: toolCall('nothing', {}) } },
  { name: 'a tool hidden from the key', request: { headers: withKey('read'), body: toolCall('create_project', { name: 'Example', domain: 'example.com' }) } },
  { name: 'a hidden tool with a wrong input', request: { headers: withKey('read'), body: toolCall('create_project', {}) } },
  { name: 'a tool without a name', request: { headers: withKey(), body: message('tools/call', { arguments: {} }) } },
  { name: 'a call without params', request: { headers: withKey(), body: message('tools/call') } },
  { name: 'no arguments where none are needed', request: { headers: withKey(), body: toolCall('list_projects') } },
  { name: 'no arguments where some are needed', request: { headers: withKey(), body: toolCall('get_project') } },
  { name: 'null as the arguments', request: { headers: withKey(), body: toolCall('list_projects', null) } },
  { name: 'a list as the arguments', request: { headers: withKey(), body: toolCall('list_projects', []) } },
  { name: 'arguments for a tool that takes none', request: { headers: withKey(), body: toolCall('list_projects', { not_known: 'x' }) } },
  { name: 'several wrong arguments', request: { headers: withKey(), body: toolCall('create_project', { name: '  ', domain: 'ab', market: 'us', language: 7 }) } },
  { name: 'a call with a mark for its progress', request: { headers: withKey(), body: toolCall('list_projects', {}, { _meta: { progressToken: 'first' } }) } },
  { name: 'a call as a task', request: { headers: withKey(), body: toolCall('list_projects', {}, { task: { ttl: 1000 } }) } },
];

const project = '3f2504e0-4f89-41d3-9a0c-0305e82c3301';
const longReason = 'word '.repeat(120);

// The same answers for a tool of the workspace and for a free one, which tell a refusal in two ways.
const apiAnswers = {
  'one sentence': { status: 404, body: { message: 'Project not found.' } },
  'several sentences': { status: 400, body: { message: ['First reason. ', '', 7, 'Second reason.'], error: 'Bad Request' } },
  'a long reason': { status: 400, body: { message: [longReason, 'More.'] } },
  'an empty message': { status: 409, body: { message: ' ' } },
  'a message that is no text': { status: 409, body: { message: { inner: true } } },
  'no message': { status: 500, body: { error: 'Broken' } },
  'a refusal that is no JSON': { status: 502, headers: { 'content-type': 'text/html' }, body: '<h1>Bad gateway</h1>' },
  'a refusal without a body': { status: 503, body: '' },
  'a wait': { status: 429, headers: { 'retry-after': '60' }, body: { message: 'Too many requests.' } },
  'a wait without a message': { status: 429, headers: { 'retry-after': '60' }, body: {} },
  'created': { status: 201, body: { id: project } },
  'no content': { status: 204, body: '' },
  'an answer that is no JSON': { status: 200, body: 'ready' },
  'a redirect': { status: 302, headers: { location: '/elsewhere' }, body: {} },
  'a closed connection': 'closed',
  'null': { status: 200, body: 'null' },
  'numbers': { status: 200, body: '{"whole":1.0,"small":0.1,"exponent":1e21,"tiny":1e-7,"large":9007199254740993,"minus":-0,"many":1.2345678901234567890}' },
  'names that look like numbers': { status: 200, body: '{"b":1,"10":2,"a":3,"9":4,"b":5}' },
  'signs': { status: 200, body: '{"text":"ä \\u00e9 \\u2028 \\ud83d\\ude00 / \\/ \\u0007 < > &","spaces" : [ 1 , 2 ] }' },
};
export const answerCases = ['list_projects', 'list_public_tools'].flatMap((tool) => Object.entries(apiAnswers).map(([name, api]) =>
  ({ name: tool + ': ' + name, api, request: { headers: withKey(), body: toolCall(tool, {}) } })));
// The free tools wait for 100 seconds, with the same words at the end.
answerCases.push({ name: 'list_projects: never an answer', api: 'never', request: { headers: withKey(), body: toolCall('list_projects', {}) } });

const issuer = 'https://identity.example.com';
const resource = 'https://tools.example.com/mcp';
const boundKey = 'bound-key-'.padEnd(40, 'x');

/** Settings with a made-up issuer, and one request for each kind of token. No token is written to the record. */
export async function signedTokens(oldCode) {
  const entry = createRequire(join(oldCode, 'apps/mcp/package.json')).resolve('jose');
  const { SignJWT, exportJWK, generateKeyPair } = await import(pathToFileURL(entry).href);
  const pairs = { ES256: await generateKeyPair('ES256'), EdDSA: await generateKeyPair('EdDSA'), RS256: await generateKeyPair('RS256'),
    PS256: await generateKeyPair('PS256'), ES384: await generateKeyPair('ES384'), unknown: await generateKeyPair('ES256') };
  const published = Object.entries(pairs).filter(([name]) => name !== 'unknown');
  const keys = await Promise.all(published.map(async ([alg, pair]) => ({ ...(await exportJWK(pair.publicKey)), kid: alg, alg })));
  const settings = { PINLER_MCP_OIDC_ISSUER: issuer, PINLER_MCP_PUBLIC_URL: resource, PINLER_MCP_JWKS_URL: issuer + '/keys',
    PINLER_MCP_OIDC_BINDINGS: JSON.stringify({ 'company-reader': boundKey }), PINLER_RECORD_PUBLIC_KEYS: JSON.stringify({ keys }) };

  const now = Math.floor(Date.now() / 1000);
  const good = { iss: issuer, aud: resource, sub: 'company-reader', scope: 'pinler:research', iat: now, exp: now + 600 };
  const sign = (claims, { key = 'ES256', alg = key, kid = key } = {}) => new SignJWT(claims).setProtectedHeader({ alg, kid }).sign(pairs[key].privateKey);
  const request = (token) => ({ headers: withKey(token), body: ping });
  const signed = { 'a good token': [good], 'several audiences': [{ ...good, aud: ['https://other.example.com', resource] }],
    'several scopes': [{ ...good, scope: 'openid pinler:research profile' }], 'no limit before': [{ ...good, nbf: now - 10 }],
    ...Object.fromEntries(['EdDSA', 'RS256', 'PS256', 'ES384'].map((key) => ['signed with ' + key, [good, { key }]])),
    'a key nobody published': [good, { key: 'unknown', alg: 'ES256', kid: 'unknown' }], 'a foreign signature': [good, { key: 'unknown', alg: 'ES256', kid: 'ES256' }],
    'another audience': [{ ...good, aud: 'https://other.example.com/mcp' }], 'the audience with a slash': [{ ...good, aud: resource + '/' }],
    'another issuer': [{ ...good, iss: 'https://other.example.com' }], 'a missing scope': [{ ...good, scope: 'openid' }], 'no scope': [{ ...good, scope: undefined }],
    'the scope as a list': [{ ...good, scope: ['pinler:research'] }], 'an unbound person': [{ ...good, sub: 'somebody' }], 'a name of every object': [{ ...good, sub: 'toString' }],
    'no person': [{ ...good, sub: undefined }], 'no time of issue': [{ ...good, iat: undefined }], 'no end': [{ ...good, exp: undefined }],
    'an end a minute ago': [{ ...good, iat: now - 700, exp: now - 60 }], 'a start in an hour': [{ ...good, nbf: now + 3600 }], 'issued in an hour': [{ ...good, iat: now + 3600, exp: now + 7200 }] };
  const cases = [
    { name: 'the document about the resource', request: { method: 'GET', path: '/.well-known/oauth-protected-resource/mcp' } },
    { name: 'the same without the path', request: { method: 'GET', path: '/.well-known/oauth-protected-resource' } },
    { name: 'no credential', request: { headers: usualHeaders, body: ping } },
    { name: 'the key is refused', check: { status: 401, body: {} }, request: { headers: withKey(), body: ping } },
    { name: 'a key', request: { headers: withKey(), body: ping } },
    { name: 'a key with two dots', request: request('one.two.three') },
  ];
  for (const [name, [claims, how]] of Object.entries(signed)) cases.push({ name, shown: 'a signed token', request: request(await sign(claims, how)) });
  return { settings, cases };
}
