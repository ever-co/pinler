import assert from 'node:assert/strict';
import { test } from 'node:test';
import { checkSiteOwnership, ownershipMetaTag, ownershipMetaValues, ownershipRecord } from '../dist/index.js';

const token = 'Qm9va2luZ3NBcmVGdWxsMjAyNg';

function page(status, body = '', location = null) {
  const headers = new Headers();
  if (location) headers.set('location', location);
  return { status, body, headers };
}

const noRecord = async () => {
  throw Object.assign(new Error('queryTxt ENODATA'), { code: 'ENODATA' });
};

test('the record and the tag name this project\'s token', () => {
  assert.equal(ownershipRecord(token), 'pinler-site-verification=' + token);
  assert.equal(ownershipMetaTag(token), '<meta name="pinler-site-verification" content="' + token + '">');
});

test('meta values are read whatever the quotes, the order or the case of the attributes', () => {
  const html = '<head><meta charset="utf-8"><META content=\'one\' NAME="Pinler-Site-Verification">'
    + '<meta name=pinler-site-verification content=two /><meta name="description" content="' + token + '"></head>';
  assert.deepEqual(ownershipMetaValues(html), ['one', 'two']);
});

test('a TXT record on the host proves ownership, split into strings or not, before the page is read', async () => {
  const asked = [];
  const read = async () => assert.fail('The page must not be read once the record is found.');
  const record = ownershipRecord(token);
  const result = await checkSiteOwnership('slotwise.example.com', token, {
    resolveTxt: async host => {
      asked.push(host);
      return [['v=spf1 -all'], [record.slice(0, 10), record.slice(10)]];
    },
    readPage: read,
  });
  assert.deepEqual(result, { verified: true, method: 'dns', problems: [] });
  assert.deepEqual(asked, ['slotwise.example.com']);
});

test('without the record, a meta tag on the home page proves ownership, after redirects on the domain', async () => {
  const read = [];
  const result = await checkSiteOwnership('slotwise.example.com', token, {
    resolveTxt: noRecord,
    readPage: async (url, domain) => {
      read.push([url.href, domain]);
      if (url.hostname === 'slotwise.example.com') return page(301, '', 'https://www.slotwise.example.com/en/');
      return page(200, '<html><head>' + ownershipMetaTag(token) + '</head></html>');
    },
  });
  assert.deepEqual(result, { verified: true, method: 'meta', problems: [] });
  assert.deepEqual(read, [['https://slotwise.example.com/', 'slotwise.example.com'],
    ['https://www.slotwise.example.com/en/', 'slotwise.example.com']]);
});

test('when neither proves it, each problem says what to fix', async () => {
  const wrongRecord = async () => [['pinler-site-verification=another']];
  const otherTag = async () => page(200, '<meta name="pinler-site-verification" content="another">');
  const missing = await checkSiteOwnership('slotwise.example.com', token, { resolveTxt: wrongRecord, readPage: otherTag });
  assert.equal(missing.verified, false);
  assert.equal(missing.method, null);
  assert.match(missing.problems[0], /do not include pinler-site-verification=Qm9v/);
  assert.match(missing.problems[1], /https:\/\/slotwise\.example\.com\/ has no pinler-site-verification meta tag/);

  const down = await checkSiteOwnership('slotwise.example.com', token, {
    resolveTxt: async () => { throw Object.assign(new Error('timeout'), { code: 'ETIMEOUT' }); },
    readPage: async () => page(200, ownershipMetaTag('another')),
  });
  assert.equal(down.problems[0], 'DNS did not answer for slotwise.example.com. Try again in a few minutes.');

  const notFound = await checkSiteOwnership('slotwise.example.com', token, { resolveTxt: noRecord,
    readPage: async () => page(404) });
  assert.deepEqual(notFound.problems, ['slotwise.example.com has no TXT record yet.',
    'https://slotwise.example.com/ answered 404.']);

  const looping = await checkSiteOwnership('slotwise.example.com', token, { resolveTxt: noRecord,
    readPage: async url => page(302, '', url.href + 'a/') });
  assert.equal(looping.problems[1], 'https://slotwise.example.com/ redirects more than 3 times.');
});

test('a home page that cannot be read gets a sentence its owner can act on, never the network error', async () => {
  const problemFor = async error => {
    const result = await checkSiteOwnership('slotwise.example.com', token, { resolveTxt: noRecord,
      readPage: async () => { throw error; } });
    return result.problems[1];
  };
  const noAddress = Object.assign(new Error('getaddrinfo ENOTFOUND slotwise.example.com'), { code: 'ENOTFOUND' });
  const refusedSocket = Object.assign(new Error('connect ECONNREFUSED 203.0.113.7:443'), { code: 'ECONNREFUSED' });
  const refused = new TypeError('fetch failed', { cause: refusedSocket });
  const slow = new DOMException('The operation was aborted due to timeout', 'TimeoutError');
  const privateAddress = new Error('The site must resolve exclusively to public internet addresses.');
  assert.equal(await problemFor(noAddress), 'https://slotwise.example.com/ has no address in DNS yet.');
  assert.equal(await problemFor(refused),
    'Pinler could not connect to https://slotwise.example.com/. Check that the site is online.');
  assert.equal(await problemFor(slow),
    'https://slotwise.example.com/ did not answer in time. Try again in a few minutes.');
  assert.equal(await problemFor(privateAddress), 'The site must resolve exclusively to public internet addresses.');
});
