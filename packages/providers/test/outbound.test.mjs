import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { fetch } from 'undici';
import { pinnedAgent, postPublic, requestPublic } from '../dist/index.js';

test('a pinned agent refuses private addresses unless the operator allows them', async () => {
  await assert.rejects(pinnedAgent(new URL('http://127.0.0.1:9/')), /public internet addresses/);
  await assert.rejects(pinnedAgent(new URL('http://[::1]:9/')), /public internet addresses/);
  await assert.rejects(pinnedAgent(new URL('http://10.0.0.8/')), /public internet addresses/);

  const server = createServer((_request, response) => response.end('reached'));
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const url = new URL('http://localhost:' + server.address().port + '/');
  const dispatcher = await pinnedAgent(url, { allowPrivate: true });
  try {
    const response = await fetch(url, { dispatcher });
    assert.equal(await response.text(), 'reached');
  } finally {
    await dispatcher.close();
    server.close();
  }
});

test('posting to a site reports its status and never follows a redirect', async () => {
  const received = [];
  const server = createServer((request, response) => {
    let body = '';
    request.on('data', (chunk) => { body += chunk; });
    request.on('end', () => {
      received.push({ path: request.url, body, signature: request.headers['x-test'], agent: request.headers['user-agent'] });
      if (request.url === '/moved') {
        response.writeHead(307, { location: '/inside' });
        response.end();
        return;
      }
      response.writeHead(202);
      response.end('accepted');
    });
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const base = 'http://127.0.0.1:' + server.address().port;
  try {
    await assert.rejects(postPublic(new URL(base + '/hook'), '{}', { headers: {} }), /public internet addresses/);
    const sent = await postPublic(new URL(base + '/hook'), '{"a":1}', { headers: { 'x-test': 'signed' }, allowPrivate: true });
    assert.equal(sent.status, 202);
    const moved = await postPublic(new URL(base + '/moved'), '{}', { headers: {}, allowPrivate: true });
    assert.equal(moved.status, 307);
    assert.deepEqual(received.map((entry) => entry.path), ['/hook', '/moved']);
    assert.equal(received[0].body, '{"a":1}');
    assert.equal(received[0].signature, 'signed');
    assert.equal(received[0].agent, 'EverPinler/0.1');
  } finally {
    server.close();
  }
});

test('a request to a site reads its answer up to a limit and never follows a redirect', async () => {
  const server = createServer((request, response) => {
    if (request.url === '/moved') {
      response.writeHead(301, { location: '/inside' });
      response.end();
      return;
    }
    if (request.url === '/large') {
      response.end('x'.repeat(2048));
      return;
    }
    if (request.url === '/bytes') {
      const chunks = [];
      request.on('data', (chunk) => chunks.push(chunk));
      request.on('end', () => {
        response.writeHead(200, { 'content-type': 'image/png' });
        response.end(Buffer.concat(chunks).reverse());
      });
      return;
    }
    let body = '';
    request.on('data', (chunk) => { body += chunk; });
    request.on('end', () => response.end(JSON.stringify({ method: request.method, body })));
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const base = 'http://127.0.0.1:' + server.address().port;
  try {
    await assert.rejects(requestPublic(new URL(base + '/echo'), { method: 'GET', headers: {} }), /public internet addresses/);
    const echoed = await requestPublic(new URL(base + '/echo'), { method: 'PUT', headers: {}, body: 'hello', allowPrivate: true });
    assert.deepEqual([echoed.status, JSON.parse(echoed.text)], [200, { method: 'PUT', body: 'hello' }]);
    const image = Uint8Array.from([0x89, 0x50, 0x4e, 0x47, 0xff, 0x00]);
    const bytes = await requestPublic(new URL(base + '/bytes'), { method: 'POST', headers: {}, body: image, allowPrivate: true });
    assert.deepEqual([...bytes.bytes], [0x00, 0xff, 0x47, 0x4e, 0x50, 0x89]);
    assert.equal(bytes.contentType, 'image/png');
    const moved = await requestPublic(new URL(base + '/moved'), { method: 'GET', headers: {}, allowPrivate: true });
    assert.equal(moved.status, 301);
    await assert.rejects(requestPublic(new URL(base + '/large'), { method: 'GET', headers: {}, allowPrivate: true, maxBytes: 1024 }),
      /more than 1024 bytes/);
  } finally {
    server.close();
  }
});
