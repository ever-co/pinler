import assert from 'node:assert/strict';
import { test } from 'node:test';
import { contactPoints, isRoleAddress } from '../dist/index.js';

const page = 'https://blog.example.org/best-booking-apps';

const article = `<!doctype html><html lang="en"><head>
<title>The 9 best salon booking apps</title>
<meta name="author" content="Dana Reyes">
<script type="application/ld+json">{"@context":"https://schema.org","@graph":[{"@type":"Article",
"author":[{"@type":"Person","name":"Dana Reyes","url":"https://blog.example.org/authors/dana"},"Sam Okafor"]}]}</script>
<script type="application/ld+json">{ not json</script>
</head><body>
<nav><a href="/about">About</a> <a href="https://www.blog.example.org/contact-us">Contact us</a></nav>
<article><p>By <a rel="author" href="/authors/dana">Dana Reyes</a></p>
<p>Tips? Write to <a href="mailto:Editor@Blog.example.org?subject=Hello">the editor</a> or tips@blog.example.org.</p>
<img src="/logo@2x.png" alt=""><p>Logo file logo@2x.png and noreply@blog.example.org are not addresses.</p>
<a href="https://other.example.net/contact">Their contact page</a>
<script>var hidden = "script@blog.example.org";</script>
</article></body></html>`;

test('a page lists its authors, author pages, addresses and contact page as it shows them', () => {
  const points = contactPoints(article, page);
  const of = (kind) => points.filter(point => point.kind === kind).map(point => point.value);
  assert.deepEqual(of('author'), ['Dana Reyes', 'Sam Okafor']);
  assert.deepEqual(of('author-page'), ['https://blog.example.org/authors/dana']);
  assert.deepEqual(of('contact-page'), ['https://www.blog.example.org/contact-us']);
  assert.deepEqual(of('email'), ['editor@blog.example.org', 'tips@blog.example.org']);
  const editor = points.find(point => point.value === 'editor@blog.example.org');
  assert.equal(editor.label, 'the editor');
  assert.equal(editor.role, true);
  assert.equal(editor.page, page);
  assert.ok(points.filter(point => point.kind !== 'email').every(point => point.role === false));
});

test('a personal address is not a role address, and a plus tag does not change that', () => {
  assert.equal(isRoleAddress('dana@blog.example.org'), false);
  assert.equal(isRoleAddress('press+salons@blog.example.org'), true);
  const points = contactPoints('<p>Reach <a href="mailto:dana%40blog.example.org">dana@blog.example.org</a></p>', page);
  assert.deepEqual(points, [{ kind: 'email', value: 'dana@blog.example.org', label: null, page, role: false }]);
});

test('a page with no way to reach anyone gives an empty list, and a broken mailto is skipped', () => {
  assert.deepEqual(contactPoints('<html><body><p>Nothing here.</p></body></html>', page), []);
  assert.deepEqual(contactPoints('<a href="mailto:%E0%A4%A">x</a><a href="mailto:">y</a>', page), []);
});

test('the contact page must be on the same site and other than the page itself', () => {
  const self = '<a href="/contact">Contact</a>';
  assert.deepEqual(contactPoints(self, 'https://blog.example.org/contact'), []);
  const written = '<a href="/write-for-us">Write for us</a><a href="/team">Get in touch</a>';
  assert.deepEqual(contactPoints(written, page).map(point => point.value), ['https://blog.example.org/write-for-us']);
});

test('an address in a block of its own is never glued to the text of the blocks around it', () => {
  const list = '<ul><li>Contact</li><li>editor@blog.example.org</li><li>Phone</li></ul>'
    + '<table><tr><td>Tips</td><td>tips@blog.example.org</td></tr></table><p>Write to<br>dana@blog.example.org</p>';
  assert.deepEqual(contactPoints(list, page).map(point => point.value),
    ['editor@blog.example.org', 'tips@blog.example.org', 'dana@blog.example.org']);
});

test('a page with many authors still gives its addresses and its contact page', () => {
  const authors = Array.from({ length: 25 }, (_, index) => ({ '@type': 'Person', name: 'Writer ' + index,
    url: 'https://blog.example.org/authors/' + index }));
  const crowded = '<script type="application/ld+json">' + JSON.stringify({ '@type': 'Article', author: authors })
    + '</script><a href="/contact">Contact</a><p><a href="mailto:editor@blog.example.org">Editor</a></p>';
  const points = contactPoints(crowded, page);
  const count = (kind) => points.filter(point => point.kind === kind).length;
  assert.deepEqual([count('author'), count('author-page'), count('contact-page'), count('email')], [3, 3, 1, 1]);
  assert.equal(points.find(point => point.kind === 'email').value, 'editor@blog.example.org');
});

test('the authors are the page\'s own, never those of the reviews or products it lists', () => {
  const products = Array.from({ length: 25 }, (_, index) => ({ '@type': 'Product', name: 'App ' + index,
    review: { '@type': 'Review', author: { '@type': 'Person', name: 'Reviewer ' + index } } }));
  const data = { '@context': 'https://schema.org', '@graph': [
    { '@type': 'WebPage', mainEntity: { '@type': 'Article', author: { '@type': 'Person', name: 'Dana Reyes' } } },
    { '@type': 'ItemList', itemListElement: products.map(item => ({ '@type': 'ListItem', item })) }] };
  const list = '<script type="application/ld+json">' + JSON.stringify(data) + '</script>'
    + '<script type="application/ld+json">' + JSON.stringify({ '@type': 'Review', author: 'Sam Okafor' }) + '</script>';
  assert.deepEqual(contactPoints(list, page).map(point => point.value), ['Dana Reyes', 'Sam Okafor']);
});
