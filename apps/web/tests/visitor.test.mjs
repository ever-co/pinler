import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import test from 'node:test';
import { readRequestFromAddress, siteInRequest, solveChallenge } from '../src/lib/visitor.ts';

test('the first site named in a request becomes the project', () => {
  assert.equal(siteInRequest('How is example.com cited in AI answers?'), 'example.com');
  assert.equal(siteInRequest('Audit https://www.Shop.Example.co.uk/pricing for me'), 'shop.example.co.uk');
  assert.equal(siteInRequest('My site is acme.io.'), 'acme.io');
  assert.equal(siteInRequest('Compare acme.io, rival.com and other.org'), 'acme.io');
  assert.equal(siteInRequest('Why do answers ignore my pricing page?'), null);
  assert.equal(siteInRequest('Is node.js or robots.txt a ranking factor?'), null);
});

test('the browser proof meets the zero bits the API asks for', async () => {
  const challenge = 'v1.1796000000000.' + 'a'.repeat(32) + '.signature';
  const proof = await solveChallenge(challenge, 8);
  const digest = createHash('sha256').update(challenge + ':' + proof).digest();
  assert.equal(digest[0], 0);
  assert.match(proof, /^[0-9a-z]{1,32}$/);
});

test('the request is read from the fragment, or from the query of a form sent without scripts, then cleared', () => {
  const addresses = [];
  function visit(href) {
    globalThis.window = {
      location: { href },
      history: { replaceState: (_state, _title, address) => addresses.push(address) }
    };
    return readRequestFromAddress();
  }
  try {
    assert.equal(visit('https://app.pinler.com/start#prompt=Audit%20acme.io%20'), 'Audit acme.io');
    assert.equal(visit('https://app.pinler.com/start?prompt=Audit+acme.io&ref=home'), 'Audit acme.io');
    assert.equal(visit('https://app.pinler.com/start?prompt=' + 'a'.repeat(900)).length, 800);
    assert.equal(visit('https://app.pinler.com/start'), null);
    assert.deepEqual(addresses, ['/start', '/start?ref=home', '/start']);
  } finally {
    delete globalThis.window;
  }
});
