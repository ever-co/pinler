import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { checkIndexNowKey, indexNowKeyLocation, indexNowOutcome, newIndexNowKey, submitToIndexNow } from '../dist/index.js';

test('a new key fits the protocol and its file sits at the root of the site', () => {
  const key = newIndexNowKey();
  assert.match(key, /^[a-f0-9]{32}$/);
  assert.notEqual(newIndexNowKey(), key);
  assert.equal(indexNowKeyLocation('https://www.slotwise.example.com', 'abcd1234'),
    'https://www.slotwise.example.com/abcd1234.txt');
});

test('a submission posts the host, key, key file and addresses as JSON', async () => {
  const received = [];
  const server = createServer((request, response) => {
    let body = '';
    request.on('data', (chunk) => { body += chunk; });
    request.on('end', () => {
      received.push({ type: request.headers['content-type'], body: JSON.parse(body) });
      response.writeHead(202);
      response.end();
    });
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const endpoint = 'http://127.0.0.1:' + server.address().port + '/indexnow';
  const submission = { host: 'slotwise.example.com', key: 'abcd1234', keyLocation: 'https://slotwise.example.com/abcd1234.txt',
    urlList: ['https://slotwise.example.com/blog/salon-no-shows'] };
  try {
    await assert.rejects(submitToIndexNow(submission, { endpoint }), /public internet addresses/);
    const sent = await submitToIndexNow(submission, { endpoint, allowPrivate: true });
    assert.equal(sent.status, 202);
    assert.deepEqual(received, [{ type: 'application/json; charset=utf-8', body: submission }]);
  } finally {
    server.close();
  }
});

test('each IndexNow answer says whether the address got through and whether to try again', () => {
  const where = 'https://slotwise.example.com/abcd1234.txt';
  const outcome = (status) => {
    const { accepted, retry } = indexNowOutcome(status, where);
    return [status, accepted, retry];
  };
  assert.deepEqual([200, 202, 400, 403, 422, 429, 500].map(outcome), [
    [200, true, false], [202, true, false], [400, false, false], [403, false, true], [422, false, false],
    [429, false, true], [500, false, true],
  ]);
  assert.equal(indexNowOutcome(403, where).message, 'The search engines did not find the key at ' + where + '.');
});

test('the key file check reads the file the way a search engine does', async () => {
  const where = 'https://slotwise.example.com/abcd1234.txt';
  const answering = (status, body) => async (url, domain, options) => {
    assert.deepEqual([url.href, domain, options.accept], [where, 'slotwise.example.com', 'text/plain']);
    return { status, body };
  };
  const check = (read) => checkIndexNowKey(where, 'abcd1234', 'slotwise.example.com', read);
  assert.deepEqual(await check(answering(200, 'abcd1234\n')), { found: true, message: 'The key file is in place.' });
  assert.equal((await check(answering(200, '<!doctype html><title>Home</title>'))).message,
    where + ' answers, but the file does not hold the key.');
  assert.equal((await check(answering(404, 'Not found'))).message, where + ' answered 404. It must answer 200 with the key.');
  const refused = async () => { throw new Error('The site must resolve exclusively to public internet addresses.'); };
  assert.deepEqual(await check(refused),
    { found: false, message: 'The site must resolve exclusively to public internet addresses.' });
  const down = async () => { throw new Error('connect ECONNREFUSED'); };
  assert.equal((await check(down)).message, 'Pinler could not reach ' + where + '.');
});
