import assert from 'node:assert/strict';
import { test } from 'node:test';
import { commonsApi, OpenImageError, openImage, openLicense, searchOpenImages } from '../dist/index.js';

const file = (title, index, overrides = {}) => ({
  title: 'File:' + title,
  index,
  imageinfo: [{
    mime: 'image/jpeg', width: 4000, thumbwidth: 1200, thumbheight: 800,
    thumburl: 'https://upload.wikimedia.org/thumb/' + encodeURIComponent(title) + '?utm_source=commons.wikimedia.org&utm_content=thumbnail',
    descriptionurl: 'https://commons.wikimedia.org/wiki/File:' + title.replaceAll(' ', '_'),
    extmetadata: {
      LicenseShortName: { value: 'CC BY-SA 4.0' },
      LicenseUrl: { value: 'https://creativecommons.org/licenses/by-sa/4.0' },
      Artist: { value: '<a href="//commons.wikimedia.org/wiki/User:Lena">Lena &amp; Co</a>' },
      AttributionRequired: { value: 'true' },
      ImageDescription: { value: '<p>A salon chair by the window.</p>' },
    },
    ...overrides,
  }],
});

function commons(t, pages, status = 200) {
  const native = globalThis.fetch;
  const calls = [];
  globalThis.fetch = async (url, init) => {
    calls.push({ url: new URL(String(url)), headers: new Headers(init.headers) });
    if (status !== 200) return new Response('busy', { status });
    return Response.json({ query: { pages } });
  };
  t.after(() => { globalThis.fetch = native; });
  return calls;
}

test('only licences a commercial site can use with a credit are open', () => {
  for (const name of ['Public domain', 'CC0', 'CC BY 2.0', 'CC BY-SA 4.0', 'CC BY-SA 3.0 de', 'CC BY-SA 2.5,2.0,1.0']) {
    assert.equal(openLicense(name), true, name);
  }
  for (const name of ['CC BY-NC 4.0', 'CC BY-ND 2.0', 'CC BY-NC-SA 3.0', 'GFDL', 'All rights reserved', '']) {
    assert.equal(openLicense(name), false, name);
  }
});

test('a search keeps openly licensed photos wide enough for a cover, in search order, with a credit', async t => {
  const calls = commons(t, [
    file('Second chair.jpg', 2),
    file('First chair.jpg', 1),
    file('Not for shops.jpg', 3, { extmetadata: { LicenseShortName: { value: 'CC BY-NC 4.0' } } }),
    file('Tiny.jpg', 4, { width: 320 }),
    file('Diagram.svg', 5, { mime: 'image/svg+xml' }),
    file('Plain.jpg', 6, { extmetadata: { LicenseShortName: { value: 'CC0' }, AttributionRequired: { value: 'false' } } }),
  ]);
  const images = await searchOpenImages('  salon chair ');
  assert.deepEqual(images.map(image => image.title), ['First chair.jpg', 'Second chair.jpg', 'Plain.jpg']);
  const [first, , plain] = images;
  assert.deepEqual(first, {
    source: 'commons',
    url: 'https://upload.wikimedia.org/thumb/First%20chair.jpg',
    width: 1200, height: 800,
    page: 'https://commons.wikimedia.org/wiki/File:First_chair.jpg',
    title: 'First chair.jpg',
    description: 'A salon chair by the window.',
    license: 'CC BY-SA 4.0',
    licenseUrl: 'https://creativecommons.org/licenses/by-sa/4.0',
    creator: 'Lena & Co',
    attributionRequired: true,
    credit: 'Photo: Lena & Co, CC BY-SA 4.0, via Wikimedia Commons',
  });
  assert.deepEqual([plain.creator, plain.attributionRequired, plain.credit],
    [null, false, 'Photo via Wikimedia Commons, CC0']);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url.origin + calls[0].url.pathname, commonsApi);
  assert.equal(calls[0].url.searchParams.get('gsrsearch'), 'salon chair filetype:bitmap');
  assert.equal(calls[0].url.searchParams.get('gsrnamespace'), '6');
  assert.match(calls[0].headers.get('user-agent'), /^EverPinler\/[\d.]+ \(https:\/\/github\.com\/ever-co\/pinler\)$/);
  assert.deepEqual(await searchOpenImages('   '), []);
  assert.equal(calls.length, 1);
});

test('one file is read again from its Commons page, and a file that cannot be a cover is refused', async t => {
  const calls = commons(t, [file('First chair.jpg', 1)]);
  const image = await openImage('https://commons.wikimedia.org/wiki/File:First_chair.jpg');
  assert.equal(image.license, 'CC BY-SA 4.0');
  assert.equal(calls[0].url.searchParams.get('titles'), 'File:First chair.jpg');
  for (const page of ['https://example.com/wiki/File:First_chair.jpg', 'http://commons.wikimedia.org/wiki/File:A.jpg',
    'https://commons.wikimedia.org/wiki/Category:Salons', 'not an address']) {
    await assert.rejects(openImage(page), error => error instanceof OpenImageError && !error.unavailable, page);
  }
  assert.equal(calls.length, 1);
});

test('a file Commons does not have is refused', async t => {
  commons(t, [{ title: 'File:Gone.jpg', missing: true }]);
  await assert.rejects(openImage('https://commons.wikimedia.org/wiki/File:Gone.jpg'), /not on Wikimedia Commons/);
});

test('a file under a closed licence is refused with the licences that work', async t => {
  commons(t, [file('Shop.jpg', 1, { extmetadata: { LicenseShortName: { value: 'CC BY-ND 4.0' } } })]);
  await assert.rejects(openImage('https://commons.wikimedia.org/wiki/File:Shop.jpg'), /CC BY or CC BY-SA licence/);
});

test('Commons refusing or not answering is an error a person can act on', async t => {
  commons(t, [], 503);
  await assert.rejects(searchOpenImages('salon'), error => error.unavailable && /answered HTTP 503/.test(error.message));
});
