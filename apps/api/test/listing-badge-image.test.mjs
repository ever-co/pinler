import assert from 'node:assert/strict';
import test from 'node:test';
import { listingBadgeImage, listingBadgeValue } from '../dist/listing-badge-image.js';

test('the listing badge says how many sites list the product', () => {
  assert.equal(listingBadgeValue(0), 'no sites yet');
  assert.equal(listingBadgeValue(1), '1 site');
  assert.equal(listingBadgeValue(12), '12 sites');
});

test('the listing badge image is a self-contained SVG with a readable title', () => {
  const image = listingBadgeImage(12);
  assert.match(image, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" width="\d+" height="20" role="img" aria-label="Listed on 12 sites">/);
  assert.match(image, /<title>Listed on 12 sites<\/title>/);
  assert.match(image, />listed on<\/text>/);
  assert.match(image, />12 sites<\/text>/);
  assert.doesNotMatch(image, /<script|href=|xlink|<image|url\(/);
  assert.match(listingBadgeImage(0), /<title>Not listed on any site yet<\/title>/);
});

test('the listing badge holds each word to the width its font draws', () => {
  const widths = [...listingBadgeImage(0).matchAll(/textLength="(\d+)">([^<]+)</g)].map(([, width, text]) => [text, Number(width)]);
  assert.deepEqual(widths, [['listed on', 47], ['no sites yet', 64]]);
});

test('the listing badge grows with its number', () => {
  const width = image => Number(/ width="(\d+)"/.exec(image)[1]);
  assert.ok(width(listingBadgeImage(120)) > width(listingBadgeImage(12)));
  assert.ok(width(listingBadgeImage(12)) > width(listingBadgeImage(1)));
});
