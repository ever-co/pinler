import assert from 'node:assert/strict';
import { test } from 'node:test';
import { articleHtml, escapeHtml, toolDocument, toolFrame, toolFrameAttributes, toolOffset, youtubeVideoId } from '../dist/index.js';

test('article HTML escapes raw HTML and unsafe links', () => {
  const html = articleHtml('# Salon\n\n<script>alert(1)</script>\n\n[go](javascript:alert(1)) and **bold**\n\n| a | b |\n|---|---|\n| 1 | 2 |\n');
  assert.match(html, /<h1>Salon<\/h1>/);
  assert.match(html, /&lt;script&gt;/);
  assert.doesNotMatch(html, /<script>/);
  assert.doesNotMatch(html, /href="javascript:/);
  assert.match(html, /<strong>bold<\/strong>/);
  assert.match(html, /<table>/);
});

test('article HTML marks the links the rule picks nofollow', () => {
  const markdown = '[ours](https://example.org/a) [theirs](https://other.test/b?x=1&y=2) [near](/pricing) '
    + '[mail](mailto:team@example.org) [bare](//third.test/c) https://fourth.test/d\n\n<a href="https://fifth.test">x</a>\n';
  const asked = [];
  const html = articleHtml(markdown, { nofollow: url => {
    asked.push(url.hostname);
    return url.hostname !== 'example.org';
  } });
  assert.deepEqual(asked, ['example.org', 'other.test', 'third.test', 'fourth.test']);
  assert.match(html, /<a href="https:\/\/example\.org\/a">ours/);
  assert.match(html, /<a href="https:\/\/other\.test\/b\?x=1&amp;y=2" rel="nofollow">theirs/);
  assert.match(html, /<a href="\/pricing">near/);
  assert.match(html, /<a href="mailto:team@example\.org">mail/);
  assert.match(html, /<a href="\/\/third\.test\/c" rel="nofollow">bare/);
  assert.match(html, /<a href="https:\/\/fourth\.test\/d" rel="nofollow">/);
  assert.match(html, /&lt;a href=&quot;https:\/\/fifth\.test&quot;&gt;/);
  assert.equal(articleHtml(markdown), articleHtml(markdown, {}));
  assert.doesNotMatch(articleHtml(markdown), /rel=/);
});

test('YouTube addresses give their video id, and anything else gives none', () => {
  for (const address of ['https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42', 'https://youtu.be/dQw4w9WgXcQ',
    'https://m.youtube.com/shorts/dQw4w9WgXcQ', 'https://youtube.com/embed/dQw4w9WgXcQ', 'http://www.youtube.com/live/dQw4w9WgXcQ']) {
    assert.equal(youtubeVideoId(address), 'dQw4w9WgXcQ', address);
  }
  for (const address of ['https://www.youtube.com/watch?v=short', 'https://www.youtube.com/channel/UC1234567890',
    'https://youtube.example.com/watch?v=dQw4w9WgXcQ', 'javascript:alert(1)', 'https://www.youtube.com/watch']) {
    assert.equal(youtubeVideoId(address), null, address);
  }
});

test('a paragraph holding only a video link becomes a player, or its address for a site that embeds it', () => {
  const markdown = 'Intro.\n\nhttps://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42\n\n'
    + '[Salon <reminders> "tips"](https://youtu.be/aaaaaaaaaaa)\n\n'
    + 'Watch https://youtu.be/bbbbbbbbbbb here.\n\n[Other](https://other.test/v)\n';
  const html = articleHtml(markdown, { nofollow: () => true });
  assert.match(html, /<figure class="pinler-video"><iframe src="https:\/\/www\.youtube-nocookie\.com\/embed\/dQw4w9WgXcQ" title="Video" /);
  assert.match(html, /embed\/aaaaaaaaaaa" title="Salon &lt;reminders&gt; &quot;tips&quot;" /);
  assert.match(html, /loading="lazy"/);
  assert.match(html, /<p>Watch <a href="https:\/\/youtu\.be\/bbbbbbbbbbb" rel="nofollow">/);
  assert.match(html, /<p><a href="https:\/\/other\.test\/v" rel="nofollow">Other<\/a><\/p>/);
  assert.equal((html.match(/<iframe /g) ?? []).length, 2);
  const addresses = articleHtml(markdown, { videos: 'address' });
  assert.doesNotMatch(addresses, /<iframe/);
  assert.match(addresses, /<p>https:\/\/www\.youtube\.com\/watch\?v=dQw4w9WgXcQ<\/p>\n<p>https:\/\/www\.youtube\.com\/watch\?v=aaaaaaaaaaa<\/p>/);
  const raw = articleHtml('<iframe src="https://www.youtube.com/embed/dQw4w9WgXcQ"></iframe>\n');
  assert.doesNotMatch(raw, /<iframe/);
});

test('plain text is escaped for fields a CMS renders as HTML', () => {
  assert.equal(escapeHtml('Salons & <no-shows> "now"'), 'Salons &amp; &lt;no-shows&gt; &quot;now&quot;');
});

test('a mini-tool runs after the opening paragraph in a sandboxed frame with no network', () => {
  const tool = { title: 'No-show "cost" calculator', height: 520,
    html: '<style>p{color:red}</style><p id="out"></p><script>document.getElementById("out").textContent = 1 < 2 && "yes";</script>' };
  const html = articleHtml('Intro with [a link](https://other.test/a).\n\n## Next\n\nMore.\n', { tool, nofollow: () => true });
  const [intro, rest] = html.split('<figure class="pinler-tool">');
  assert.equal(intro, '<p>Intro with <a href="https://other.test/a" rel="nofollow">a link</a>.</p>\n');
  assert.match(rest, /^<iframe sandbox="allow-scripts" srcdoc="&lt;!doctype html&gt;/);
  assert.match(rest, /Content-Security-Policy&quot; content=&quot;default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval'; style-src 'unsafe-inline'; img-src data:; font-src data:; form-action 'none'; base-uri 'none'&quot;/);
  assert.match(rest, /&lt;body&gt;&lt;style&gt;p\{color:red\}&lt;\/style&gt;/);
  assert.match(rest, /textContent = 1 &lt; 2 &amp;&amp; &quot;yes&quot;;/);
  assert.match(rest, /" title="No-show &quot;cost&quot; calculator" width="100%" height="520" loading="lazy" referrerpolicy="no-referrer"><\/iframe><\/figure>\n<h2>Next<\/h2>/);
  assert.equal((html.match(/<script/g) ?? []).length, 0);
  assert.equal((html.match(/<iframe /g) ?? []).length, 1);
  const quoteFirst = articleHtml('> A client said so.\n\nIntro.\n\n- one\n\n- two\n', { tool });
  assert.ok(quoteFirst.startsWith('<blockquote>\n<p>A client said so.</p>\n</blockquote>\n<p>Intro.</p>\n<figure class="pinler-tool">'),
    quoteFirst);
  const listFirst = articleHtml('- one\n\n- two\n\nIntro.\n', { tool });
  assert.ok(listFirst.includes('</ul>\n<p>Intro.</p>\n<figure class="pinler-tool">'), listFirst);
  assert.equal(listFirst.indexOf('pinler-tool'), listFirst.lastIndexOf('pinler-tool'));
  const single = articleHtml('Only one paragraph', { tool });
  assert.ok(single.startsWith('<p>Only one paragraph</p><figure class="pinler-tool">'), single);
  const headingFirst = articleHtml('## Only a heading\n', { tool });
  assert.ok(headingFirst.startsWith('<figure class="pinler-tool"><iframe sandbox="allow-scripts" '));
  assert.equal(articleHtml('Intro.\n', { tool: null }), '<p>Intro.</p>\n');
  assert.ok(toolDocument('<b>x</b>').startsWith('<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy"'));
  assert.ok(toolDocument('<b>x</b>').endsWith('<body><b>x</b></body></html>'));
});

// Puts a marker paragraph where toolOffset says, renders that, and swaps the marker for the frame. Line breaks between
// blocks do not change the page, so both sides drop them.
function placedInMarkdown(markdown, tool) {
  const marker = 'PINLERTOOLMARKER';
  const offset = toolOffset(markdown);
  let marked = marker + '\n\n' + markdown;
  if (offset !== -1) {
    marked = markdown.slice(0, offset) + '\n\n' + marker + '\n\n' + markdown.slice(offset).replace(/^(?:[ \t]*(?:\r\n|\r|\n))+/, '');
  }
  return articleHtml(marked).replace('<p>' + marker + '</p>', toolFrame(tool)).replace(/[\r\n]/g, '');
}

test('the mini-tool goes in the Markdown right where the article HTML shows it', () => {
  const tool = { title: 'Calculator', html: '<b>x</b>\n<i>y</i>', height: 300 };
  const articles = [
    'Intro with [a link](https://other.test/a).\n\n## Next\n\nMore.\n',
    '> A client said so.\n\nIntro.\n\n- one\n\n- two\n',
    '- one\n\n- two\n\nIntro.\n',
    'Only one paragraph',
    '## Only a heading\n',
    '```md\nNot a paragraph.\n\nStill code.\n```\n\nIntro after the code.\n\nMore.',
    '~~~\ncode\n~~~\nIntro right after the fence\nwith a second line\n# Heading right after\n\nMore.',
    'https://www.youtube.com/watch?v=dQw4w9WgXcQ\n\n[Salon tips](https://youtu.be/aaaaaaaaaaa)\n\nIntro after the videos.\n\nMore.',
    'Watch https://youtu.be/bbbbbbbbbbb here.\n\nMore.',
    'Title\n=====\n\n[ref]: https://example.org\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\nIntro with a [ref].\n\nMore.',
    '[^1]: The note comes first.\n\nIntro[^1] and more.\n\nNext.',
    '    indented code\n\n<div>\nraw\n</div>\n\n***\n\nIntro.\n\nNext.',
    'Intro\r\nwith CRLF.\r\n\r\nNext.\r\n',
    '\tTabbed code\n\nCafé 🙂 intro.\n\nNext.',
  ];
  for (const markdown of articles) {
    assert.equal(placedInMarkdown(markdown, tool), articleHtml(markdown, { tool }).replace(/[\r\n]/g, ''), markdown);
  }
  const afterVideos = articles[7];
  assert.equal(afterVideos.slice(toolOffset(afterVideos)), '\n\nMore.');
  const afterFence = articles[5];
  assert.equal(afterFence.slice(toolOffset(afterFence)), '\n\nMore.');
  assert.equal(toolOffset('Intro.\n\nMore.'), 'Intro.'.length);
  assert.equal(toolOffset('Intro\nwith two lines.\n\nMore.'), 'Intro\nwith two lines.'.length);
  assert.equal(toolOffset('## Only a heading\n\n- a list'), -1);
  assert.equal(toolOffset('```\nfenced\n```'), -1);
  assert.equal(toolOffset(''), -1);
});

test('the mini-tool frame is written from one list of attributes', () => {
  const tool = { title: 'Deposit "rate"', html: '<b>1 & 2</b>', height: 300 };
  const attributes = toolFrameAttributes(tool);
  assert.deepEqual(attributes.map(([name]) => name), ['sandbox', 'srcdoc', 'title', 'width', 'height', 'loading', 'referrerpolicy']);
  assert.deepEqual(attributes[1], ['srcdoc', toolDocument(tool.html)]);
  assert.equal(toolFrame(tool), '<figure class="pinler-tool"><iframe sandbox="allow-scripts" srcdoc="'
    + escapeHtml(toolDocument(tool.html)) + '" title="Deposit &quot;rate&quot;" width="100%" height="300" loading="lazy" '
    + 'referrerpolicy="no-referrer"></iframe></figure>\n');
});
