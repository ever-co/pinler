import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import { pathToFileURL } from 'node:url';
import { createProcessor, evaluate } from '@mdx-js/mdx';
import { toolDocument } from '@ever-pinler/providers';
import { articleFile, articlePath, checkedBranch, checkedFolder, checkedRepository, gitBlobSha, mdxSafe, syncBranch,
  writtenDate } from '../dist/article-file.js';

const fields = { title: 'How to cut "no-shows" at a salon', description: 'Reminders: and deposits', slug: 'salon-no-shows',
  language: 'en', date: '2026-12-08T10:00:00.000Z', updated: null, url: 'https://slotwise.example.com/blog/salon-no-shows',
  cover: null, markdown: '## Why clients miss\n\nA {slot} costs < a deposit.\n' };

test('repository, folder and branch names stay inside the repository', () => {
  assert.equal(checkedRepository(' acme/website '), 'acme/website');
  assert.equal(checkedRepository('Acme/WebSite.io'), 'acme/website.io');
  assert.throws(() => checkedRepository('acme/..'));
  assert.throws(() => checkedRepository('https://github.com/acme/website'));
  assert.equal(checkedFolder('/content/blog/'), 'content/blog');
  assert.equal(checkedFolder(''), '');
  assert.throws(() => checkedFolder('content/../secrets'));
  assert.throws(() => checkedFolder('.git/hooks'));
  assert.throws(() => checkedFolder('content\\blog'));
  assert.equal(checkedBranch('main'), 'main');
  assert.equal(checkedBranch('release/2026'), 'release/2026');
  assert.throws(() => checkedBranch('-main'));
  assert.throws(() => checkedBranch('a..b'));
  assert.throws(() => checkedBranch('main.lock'));
  assert.equal(articlePath('content/blog', 'salon-no-shows', 'mdx'), 'content/blog/salon-no-shows.mdx');
  assert.equal(articlePath('', 'salon-no-shows', 'md'), 'salon-no-shows.md');
  assert.equal(syncBranch('salon-no-shows', '0b7e44c1-aaaa-bbbb-cccc-dddddddddddd'), 'pinler/salon-no-shows-0b7e44c1');
});

test('the front matter quotes every value, and Pinler reads back the date it wrote', () => {
  const file = articleFile(fields, 'md');
  assert.match(file, /^---\ntitle: "How to cut \\"no-shows\\" at a salon"\ndescription: "Reminders: and deposits"\n/);
  assert.match(file, /\ncanonical_url: "https:\/\/slotwise.example.com\/blog\/salon-no-shows"\n---\n\n## Why clients miss/);
  assert.ok(file.includes('A {slot} costs < a deposit.'));
  assert.ok(!file.includes('updated:'));
  assert.equal(writtenDate(file), fields.date);
  assert.equal(writtenDate('# no front matter'), null);
  const separators = articleFile({ ...fields, title: 'One\u2028two' }, 'md');
  assert.ok(separators.includes('title: "One\\u2028two"'));
  const controls = articleFile({ ...fields, title: 'Next\u0085line\u0080 del\u007f end\uffff', description: 'Tab\there' }, 'md');
  assert.ok(controls.includes('title: "Next\\u0085line\\u0080 del\\u007f end\\uffff"'), controls.slice(0, 120));
  assert.ok(controls.includes('description: "Tab\\there"'));
  assert.ok(articleFile({ ...fields, title: 'Caf\u00e9 \ud83d\ude42' }, 'md').includes('title: "Caf\u00e9 \ud83d\ude42"'));
});

test('a cover adds its image, alt text and credit to the front matter, and none adds nothing', () => {
  assert.ok(!articleFile(fields, 'md').includes('cover'));
  const cover = { source: 'commons', url: 'https://upload.wikimedia.org/thumb/Salon%20chair.jpg', width: 1200, height: 800,
    alt: 'An empty "salon" chair', page: 'https://commons.wikimedia.org/wiki/File:Salon_chair.jpg', title: 'Salon chair.jpg',
    license: 'CC BY-SA 4.0', licenseUrl: null, creator: 'Lena', attributionRequired: true,
    credit: 'Photo: Lena, CC BY-SA 4.0, via Wikimedia Commons' };
  const file = articleFile({ ...fields, cover }, 'mdx');
  assert.ok(file.includes('\ncanonical_url: "https://slotwise.example.com/blog/salon-no-shows"\n'
    + 'cover: "https://upload.wikimedia.org/thumb/Salon%20chair.jpg"\n'
    + 'cover_alt: "An empty \\"salon\\" chair"\n'
    + 'cover_credit: "Photo: Lena, CC BY-SA 4.0, via Wikimedia Commons"\n---\n'), file.slice(0, 400));
});

test('MDX gets braces and angle brackets escaped outside code', () => {
  const markdown = 'Use {slug} and <b>.\n\nRun `npm i {x}` first.\n\n```js\nconst a = { b: 1 } < 2;\n```\nAfter {fence}.';
  assert.equal(mdxSafe(markdown),
    'Use \\{slug\\} and \\<b>.\n\nRun `npm i {x}` first.\n\n```js\nconst a = { b: 1 } < 2;\n```\nAfter \\{fence\\}.');
  assert.ok(articleFile(fields, 'mdx').includes('A \\{slot\\} costs \\< a deposit.'));
});

test('MDX code fences and code spans end where Markdown ends them', () => {
  const nested = '````md\n```\n{inside}\n````\nText with {env.SECRET} and <Danger />';
  assert.equal(mdxSafe(nested), '````md\n```\n{inside}\n````\nText with \\{env.SECRET\\} and \\<Danger />');
  const shorterClose = '````\n{a}\n```\n{b}\n````\n{c}';
  assert.equal(mdxSafe(shorterClose), '````\n{a}\n```\n{b}\n````\n\\{c\\}');
  const infoIsNotAClose = '```js\n{a}\n``` js\n{b}\n```\n{c}';
  assert.equal(mdxSafe(infoIsNotAClose), '```js\n{a}\n``` js\n{b}\n```\n\\{c\\}');
  assert.equal(mdxSafe('Type ``{x}` here'), 'Type ``\\{x\\}` here');
  assert.equal(mdxSafe('Run ``a ` {b} `` then {c}'), 'Run ``a ` {b} `` then \\{c\\}');
  assert.equal(mdxSafe('```not a fence ` {x}'), '```not a fence ` \\{x\\}');
});

const tool = { title: 'Deposit "rate" calculator', height: 360,
  html: '<style>\np { color: red }\n</style>\n\n<p id="o"></p>\r\n<script>o.textContent = 1 < 2 && "yes & {ok}";</script>' };
const entities = { '&amp;': '&', '&lt;': '<', '&gt;': '>', '&quot;': '"', '&#10;': '\n', '&#13;': '\r' };
const decoded = (value) => value.replace(/&(?:amp|lt|gt|quot|#10|#13);/g, entity => entities[entity]);
const bodyOf = (file) => file.slice(file.indexOf('\n---\n\n') + 6);

test('an article without a mini-tool gives the same file as before', () => {
  const article = { title: 'Salon {no-shows} "now"', description: 'Reminders: and deposits', slug: 'salon-no-shows',
    language: 'en', date: '2026-12-08T10:00:00.000Z', updated: '2026-12-09T08:30:00.000Z',
    url: 'https://slotwise.example.com/blog/salon-no-shows', tool: null,
    cover: { source: 'commons', url: 'https://upload.wikimedia.org/a.jpg', width: 1200, height: 800, alt: 'A chair',
      page: 'https://commons.wikimedia.org/wiki/File:A.jpg', title: 'A.jpg', license: 'CC BY 4.0', licenseUrl: null,
      creator: 'Lena', attributionRequired: true, credit: 'Photo: Lena' },
    markdown: '\nA {slot} costs < a deposit.\n\n```js\nconst a = { b: 1 };\n```\n\n## Why\n\nRun `npm i {x}` first.\n' };
  const frontMatter = '---\ntitle: "Salon {no-shows} \\"now\\""\ndescription: "Reminders: and deposits"\nslug: "salon-no-shows"\n'
    + 'date: "2026-12-08T10:00:00.000Z"\nupdated: "2026-12-09T08:30:00.000Z"\nlang: "en"\n'
    + 'canonical_url: "https://slotwise.example.com/blog/salon-no-shows"\ncover: "https://upload.wikimedia.org/a.jpg"\n'
    + 'cover_alt: "A chair"\ncover_credit: "Photo: Lena"\n---\n\n';
  assert.equal(articleFile(article, 'md'), frontMatter
    + 'A {slot} costs < a deposit.\n\n```js\nconst a = { b: 1 };\n```\n\n## Why\n\nRun `npm i {x}` first.\n');
  assert.equal(articleFile(article, 'mdx'), frontMatter
    + 'A \\{slot\\} costs \\< a deposit.\n\n```js\nconst a = { b: 1 };\n```\n\n## Why\n\nRun `npm i {x}` first.\n');
  const { tool: _none, ...older } = article;
  assert.equal(articleFile(older, 'md'), articleFile(article, 'md'));
});

test('a Markdown file shows the mini-tool after the opening paragraph, on one line of HTML', () => {
  const markdown = 'Salon no-shows cost\na full slot.\n\n## Deposits\n\nMore.\n';
  const file = articleFile({ ...fields, markdown, tool }, 'md');
  assert.ok(file.includes('\ncanonical_url: "https://slotwise.example.com/blog/salon-no-shows"\n'
    + 'tool_title: "Deposit \\"rate\\" calculator"\ntool_height: 360\n---\n\n'), file.slice(0, 400));
  const lines = bodyOf(file).split('\n');
  assert.deepEqual([lines[0], lines[1], lines[2], lines[4], lines[5]], ['Salon no-shows cost', 'a full slot.', '', '', '## Deposits']);
  const block = lines[3];
  assert.ok(!block.includes('\r'));
  const frame = /^<figure class="pinler-tool"><iframe sandbox="allow-scripts" srcdoc="([^"]*)" title="([^"]*)" width="100%" height="360" loading="lazy" referrerpolicy="no-referrer"><\/iframe><\/figure>$/.exec(block);
  assert.ok(frame, block);
  assert.equal(decoded(frame[1]), toolDocument(tool.html));
  assert.equal(decoded(frame[2]), tool.title);
  assert.equal(bodyOf(file), 'Salon no-shows cost\na full slot.\n\n' + block + '\n\n## Deposits\n\nMore.\n');
  assert.ok(file.endsWith('\n\nMore.\n'));

  const single = bodyOf(articleFile({ ...fields, markdown: 'Only one paragraph.', tool }, 'md'));
  assert.equal(single, 'Only one paragraph.\n\n' + block + '\n');
});

test('a Markdown file with no paragraph first puts the mini-tool first, and skips code before the first one', () => {
  const block = bodyOf(articleFile({ ...fields, markdown: 'Intro.', tool }, 'md')).split('\n')[2];
  const headings = bodyOf(articleFile({ ...fields, markdown: '## Why\n\n- one\n- two\n', tool }, 'md'));
  assert.equal(headings, block + '\n\n## Why\n\n- one\n- two\n');
  const fenced = '```md\nLooks like a paragraph.\n\nStill code.\n```\n> A quote.\n\nIntro after the code.\n    lazy line\n## Next';
  assert.equal(bodyOf(articleFile({ ...fields, markdown: fenced, tool }, 'md')),
    '```md\nLooks like a paragraph.\n\nStill code.\n```\n> A quote.\n\nIntro after the code.\n    lazy line\n\n' + block
    + '\n\n## Next\n');
  const video = 'https://www.youtube.com/watch?v=dQw4w9WgXcQ\n\nIntro after the video.\n\n\n   \nMore.';
  assert.equal(bodyOf(articleFile({ ...fields, markdown: video, tool }, 'md')),
    'https://www.youtube.com/watch?v=dQw4w9WgXcQ\n\nIntro after the video.\n\n' + block + '\n\nMore.\n');
});

// A JSX runtime that keeps the elements as plain objects, so the test reads what MDX made of the file.
const runtime = { Fragment: 'fragment', jsx: (type, props) => ({ type, props }), jsxs: (type, props) => ({ type, props }) };
function elements(node, found = []) {
  if (Array.isArray(node)) {
    for (const child of node) elements(child, found);
    return found;
  }
  if (node === null || typeof node !== 'object') return found;
  found.push(node);
  return elements(node.props.children, found);
}

test('an MDX file shows the mini-tool as JSX after the opening paragraph, and compiles', async () => {
  const markdown = 'A {slot} costs < a deposit.\n\n## Deposits\n\nMore {here}.\n';
  const file = articleFile({ ...fields, markdown, tool }, 'mdx');
  assert.ok(file.includes('\ntool_title: "Deposit \\"rate\\" calculator"\ntool_height: 360\n---\n\n'), file.slice(0, 400));
  const block = '<figure className="pinler-tool"><iframe sandbox="allow-scripts" srcDoc={' + JSON.stringify(toolDocument(tool.html))
    + '} title={' + JSON.stringify(tool.title) + '} width="100%" height={360} loading="lazy" referrerPolicy="no-referrer" /></figure>';
  assert.equal(bodyOf(file), 'A \\{slot\\} costs \\< a deposit.\n\n' + block + '\n\n## Deposits\n\nMore \\{here\\}.\n');

  const tree = elements((await evaluate(bodyOf(file), runtime)).default({}));
  assert.deepEqual(tree.map(node => node.type), ['fragment', 'p', 'figure', 'iframe', 'h2', 'p']);
  assert.equal(tree[1].props.children, 'A {slot} costs < a deposit.');
  assert.equal(tree[2].props.className, 'pinler-tool');
  assert.deepEqual(tree[3].props, { sandbox: 'allow-scripts', srcDoc: toolDocument(tool.html), title: tool.title, width: '100%',
    height: 360, loading: 'lazy', referrerPolicy: 'no-referrer' });

  const noParagraph = articleFile({ ...fields, markdown: '## Why {now}\n\n- one {a}\n- two', tool: { ...tool, title: 'Calculator' } },
    'mdx');
  assert.match(bodyOf(noParagraph), /^<figure className="pinler-tool"><iframe sandbox="allow-scripts" srcDoc=\{"[^\n]*"\} title="Calculator" [^\n]*\/><\/figure>\n\n## Why \\\{now\\\}\n\n- one \\\{a\\\}\n- two\n$/);
  const listed = elements((await evaluate(bodyOf(noParagraph), runtime)).default({}));
  assert.deepEqual(listed.map(node => node.type), ['fragment', 'figure', 'iframe', 'h2', 'ul', 'li', 'li']);
});

// Every place a block can start, with a line that starts like a module of JavaScript in it.
const blockStarts = [
  ['the start of the text', line => line + '\n\nMore.'],
  ['behind an empty line', line => 'Text.\n\n' + line],
  ['behind a heading', line => '## Heading\n' + line],
  ['behind an underlined heading', line => 'Heading\n---\n' + line],
  ['behind a list', line => '- one\n- two\n\n' + line],
  ['behind a quote', line => '> quote\n\n' + line],
  ['behind a table', line => '| a | b |\n|---|---|\n| 1 | 2 |\n\n' + line],
  ['behind a line across the page', line => 'Text.\n\n***\n' + line],
  ['behind code', line => '```js\nconst a = 1;\n```\n' + line],
  ['behind code in a list', line => '- ```js\n  const a = 1;\n' + line],
  ['behind an open fence that a list ends', line => '- one\n\n  ```js\n' + line],
  ['behind a fence that closes with a deep indent', line => '```js\nconst a = 1;\n    ```\n' + line],
  ['behind a note', line => '[^1]: note\n' + line],
];

function textOf(node) {
  if (Array.isArray(node)) return node.map(textOf).join('');
  if (typeof node === 'string') return node;
  if (node === null || typeof node !== 'object') return '';
  return textOf(node.props.children);
}

test('a line MDX would read as a module becomes text that reads the same', async () => {
  for (const line of ['export controls changed in May', 'import duties rose']) {
    for (const [place, at] of blockStarts) {
      for (const lineEnd of ['\n', '\r\n', '\r']) {
        const markdown = at(line).replaceAll('\n', lineEnd);
        const module = await evaluate(mdxSafe(markdown), runtime);
        assert.deepEqual(Object.keys(module), ['default'], place);
        assert.ok(textOf(module.default({})).includes(line), place);
      }
    }
  }
  assert.equal(mdxSafe('import duties rose\n\nexport controls changed'),
    '&#105;mport duties rose\n\n&#101;xport controls changed');
});

test('a line behind the mini-tool that MDX would read as a module becomes text', async () => {
  const markdown = 'Opening.\n\nexport controls changed in May';
  const file = articleFile({ ...fields, markdown, tool }, 'mdx');
  assert.ok(bodyOf(file).endsWith('</figure>\n\n&#101;xport controls changed in May\n'), file);
  const module = await evaluate(bodyOf(file), runtime);
  assert.ok(textOf(module.default({})).includes('export controls changed in May'));
});

test('code that opens before the mini-tool and closes behind it hides no line from the check', async () => {
  const markdown = 'Opening\n    ```\nmore\n\n```\nexport controls changed in May';
  const file = articleFile({ ...fields, markdown, tool }, 'mdx');
  assert.ok(bodyOf(file).endsWith('```\n&#101;xport controls changed in May\n'), file);
  const module = await evaluate(bodyOf(file), runtime);
  assert.deepEqual(Object.keys(module), ['default']);
});

test('a line that MDX reads as code or as more of a paragraph keeps its bytes', () => {
  for (const markdown of [
    '```js\nimport a from "b";\n\nexport default a;\n```',
    '~~~\nexport PATH=/opt/bin\n~~~',
    'Goods we\nimport from abroad',
    'Run `a\nexport b` now',
    'exported goods\n\nExport controls\n\nimport\n\n - import x',
  ]) assert.equal(mdxSafe(markdown), markdown);
});

// The compiler a site uses, with the extensions of GitHub and without them. Those are a dependency of the providers.
const providers = createRequire(new URL('../../../packages/providers/package.json', import.meta.url));
const { gfm } = await import(pathToFileURL(providers.resolve('micromark-extension-gfm')).href);
function gfmReading() {
  this.data().micromarkExtensions.push(gfm());
}
const processors = [createProcessor(), createProcessor({ remarkPlugins: [gfmReading] })];

// The expressions, elements and modules MDX finds in a body. A body it cannot compile makes the test fail.
function codeInMdx(body) {
  const found = [];
  const walk = node => {
    if (node.type.startsWith('mdx')) found.push(node.type);
    for (const child of node.children ?? []) walk(child);
  };
  for (const processor of processors) {
    walk(processor.parse(body));
    processor.processSync(body);
  }
  return found;
}

const markedPieces = ['{', '}', '<', '{1 + 1}', '{ `a` }', '<b>', '</b>', '<Chart />', '<!-- a -->', '\\{', '\\<', '\\\\{a}',
  '<https://example.com/a>', 'import a from "b"', 'export const a = 1', 'export { a }'];
const markedPlaces = [
  ['the start of a line', piece => piece + ' and more\n' + piece],
  ['a list', piece => '- one\n- ' + piece + '\n  ' + piece + '\n\n' + piece],
  ['a quote', piece => '> one\n> ' + piece + '\n' + piece],
  ['a table', piece => '| a | b |\n|---|---|\n| ' + piece + ' | `' + piece + ' | c` |\n' + piece],
  ['a heading', piece => '# ' + piece + '\n\n' + piece + '\n===\n' + piece],
  ['a note', piece => 'One.[^1]\n\n[^1]: ' + piece + '\n    ' + piece],
  ['the text of a link', piece => '[' + piece + '](/a) and ' + piece],
  ['behind an address', piece => 'See https://example.com/a' + piece + ' and ' + piece],
  ['code in a list', piece => '- ```js\n  ' + piece + '\n  ```\n\n' + piece + '\n\n```js\n' + piece + '\n```\n' + piece],
  ['code in a quote', piece => '> ```\n> ' + piece + '\n\n' + piece + '\n```\n' + piece],
  ['code in a list in a quote', piece => '> 1. ~~~\n>    ' + piece + '\n>    ~~~\n>\n> ' + piece],
  ['code nobody closes', piece => '- one\n\n  ```\n' + piece + '\n\n- ' + piece],
  ['code over two lines', piece => 'Run `a\n' + piece + '` with ' + piece + ' and `c`.\n' + piece],
];

test('no text of an article reaches MDX as an expression, an element or a module', () => {
  for (const [place, at] of markedPlaces) {
    for (const piece of markedPieces) {
      for (const lineEnd of ['\n', '\r\n', '\r']) {
        const markdown = at(piece).replaceAll('\n', lineEnd);
        assert.deepEqual(codeInMdx(mdxSafe(markdown)), [], place + ': ' + JSON.stringify(markdown));
      }
    }
  }
});

test('around the mini-tool no text of an article reaches MDX as code', () => {
  for (const [place, at] of markedPlaces) {
    for (const piece of markedPieces) {
      const markdown = 'Opening ' + piece + '\n\n' + at(piece);
      const body = bodyOf(articleFile({ ...fields, markdown, tool }, 'mdx'));
      const frame = ['mdxJsxFlowElement', 'mdxJsxFlowElement'];
      assert.deepEqual(codeInMdx(body), [...frame, ...frame], place + ': ' + piece);
    }
  }
});

test('MDX gets the text escaped beside code that a line alone does not show', () => {
  // The tests of the Rust library hold the same pairs.
  for (const [markdown, written] of [
    ['- ```js\n  a({ b });\n  ```\n\nA chair costs {price}.', '- ```js\n  a({ b });\n  ```\n\nA chair costs \\{price\\}.'],
    ['- one\n\n  ```\n  {a}\n\n- {b}', '- one\n\n  ```\n  {a}\n\n- \\{b\\}'],
    ['```\n{a}\n    ```\n{b}', '```\n{a}\n    ```\n\\{b\\}'],
    ['Run `a\nb` with {price} and `{c}`.', 'Run `a\nb` with \\{price\\} and `{c}`.'],
    ['Run `{a}\n{b}` now', 'Run `\\{a\\}\n\\{b\\}` now'],
    ['| a | b |\n|---|---|\n| `{c | d}` | e |', '| a | b |\n|---|---|\n| `\\{c | d\\}` | e |'],
    ['Already \\{price\\} and \\<b>.', 'Already \\{price\\} and \\<b>.'],
    ['Not \\\\{price} yet', 'Not \\\\\\{price\\} yet'],
    ['See https://example.com/a<b>.', 'See https://example.com/a \\<b>.'],
    ['See https://example.com/a\\<b>.', 'See https://example.com/a \\<b>.'],
    ['`{a} | b`\n--|--\nc | d', '`\\{a\\} | b`\n--|--\nc | d'],
    ['`a` | b\n--|--\n`{c | d}` | e\n===', '`a` | b\n--|--\n`\\{c | d\\}` | e\n==='],
    ['- one\n\nText\n10. ```\n{b}', '- one\n\nText\n10. ```\n\\{b\\}'],
  ]) {
    assert.equal(mdxSafe(markdown), written);
    assert.deepEqual(codeInMdx(written), []);
  }
});

test('the blob id matches the one git computes', () => {
  const content = articleFile(fields, 'md');
  const folder = mkdtempSync(join(tmpdir(), 'pinler-blob-'));
  const file = join(folder, 'article.md');
  writeFileSync(file, content);
  const fromGit = execFileSync('git', ['hash-object', '--no-filters', file], { encoding: 'utf8' }).trim();
  assert.equal(gitBlobSha(content), fromGit);
});
