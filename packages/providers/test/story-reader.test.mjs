import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readStory, StoryReadError, storyText, visibleText } from '../dist/index.js';

const document = (body, contentType = 'text/html; charset=utf-8', status = 200, headers = {}) => ({
  body,
  status,
  headers: new Headers({ 'content-type': contentType, ...headers }),
});

const paragraph = 'Salons in the region report that one booking in eight ends as a no-show, and owners say deposits cut that '
  + 'share by half within three months. ';
const story = '<html><head><title>Salons add deposits as no-shows climb</title></head><body>'
  + '<header><nav><a href="/">Home</a><a href="/business">Business</a></nav></header>'
  + '<article><h1>Salons add deposits as no-shows climb</h1>'
  + '<p>' + paragraph.repeat(5) + '</p>'
  + '<ul><li>Deposits of 10 to 20 percent</li><li><p>Reminder texts the day before</p></li></ul>'
  + '<aside>Read next: celebrity haircuts</aside><form><button>Subscribe</button></form>'
  + '<script>track()</script></article>'
  + '<footer>Copyright Example News</footer></body></html>';

function site(routes) {
  const requested = [];
  async function fetchResource(url, domain) {
    requested.push([url.href, domain]);
    return routes[url.href] ?? document('', 'text/plain', 404);
  }
  return { requested, fetchResource };
}

test('a story keeps its headings, paragraphs and list items, without navigation, asides or scripts', () => {
  const read = storyText(story);
  assert.equal(read.title, 'Salons add deposits as no-shows climb');
  assert.deepEqual(read.text.split('\n\n'), ['Salons add deposits as no-shows climb', paragraph.repeat(5).trim(),
    'Deposits of 10 to 20 percent', 'Reminder texts the day before']);
  assert.doesNotMatch(read.text, /Home|celebrity|Subscribe|track|Copyright/);
  const long = storyText('<main>' + ('<p>' + 'word '.repeat(1000) + '</p>').repeat(4) + '</main>');
  assert.ok(long.text.length <= 12_000);
  assert.equal(long.text.split('\n\n').length, 2);
});

test('a story is read after robots.txt, on the publisher site and its www address', async () => {
  const { requested, fetchResource } = site({
    'https://www.news.example.com/robots.txt': document('User-agent: *\nDisallow: /members/', 'text/plain'),
    'https://www.news.example.com/salons': document(story),
  });
  const read = await readStory('https://www.news.example.com/salons', { fetchResource });
  assert.equal(read.url, 'https://www.news.example.com/salons');
  assert.equal(read.title, 'Salons add deposits as no-shows climb');
  assert.match(read.text, /one booking in eight/);
  assert.deepEqual(requested, [['https://www.news.example.com/robots.txt', 'news.example.com'],
    ['https://www.news.example.com/salons', 'news.example.com']]);
});

test('a story Pinler may not read, cannot reach or cannot use says why', async () => {
  const robots = document('User-agent: *\nDisallow: /members/', 'text/plain');
  const cases = [
    [{ 'https://news.example.com/robots.txt': document('User-agent: *\nDisallow: /', 'text/plain') }, /robots\.txt/],
    [{ 'https://news.example.com/robots.txt': robots }, /HTTP 404/],
    [{ 'https://news.example.com/robots.txt': robots,
      'https://news.example.com/salons': document('', 'text/html', 301, { location: 'https://other.example.org/salons' }) },
    /moved to another site/],
    [{ 'https://news.example.com/robots.txt': robots,
      'https://news.example.com/salons': document('<article><p>Subscribe to read.</p></article>') }, /too little text/],
    [{ 'https://news.example.com/robots.txt': robots,
      'https://news.example.com/salons': document('%PDF', 'application/pdf') }, /not a web page/],
  ];
  for (const [routes, reason] of cases) {
    const { fetchResource } = site(routes);
    await assert.rejects(readStory('https://news.example.com/salons', { fetchResource }),
      error => error instanceof StoryReadError && reason.test(error.message));
  }
  await assert.rejects(readStory('ftp://news.example.com/salons'));
});

test('a page without paragraphs still gives the text a reader sees, without its navigation', () => {
  const page = '<html><body><nav>Home</nav><div class="entry">The <b>nine</b> booking apps we tested.</div>'
    + '<script>var x = 1;</script></body></html>';
  assert.equal(visibleText(page), 'The nine booking apps we tested.');
  assert.equal(visibleText('<article><p>Story text.</p></article><div>Other text.</div>'), 'Story text.\n\nOther text.');
});

test('the visible text keeps every heading, table cell and list item of the page, block by block', () => {
  const page = '<body><header><a href="/">Salon Weekly</a></header><article><header><h1>The 9 best salon booking '
    + 'apps</h1></header><p>Intro.</p><h4>Slotwise</h4><table><tr><td>Price</td><td>Free for one chair</td></tr>'
    + '</table><ul><li>Fast</li><li>Simple</li></ul></article><aside>Newsletter</aside><footer>Copyright</footer></body>';
  assert.equal(visibleText(page), 'The 9 best salon booking apps\n\nIntro.\n\nSlotwise\n\nPrice\n\nFree for one chair'
    + '\n\nFast\n\nSimple');
});
