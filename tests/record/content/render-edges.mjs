// SPDX-License-Identifier: Apache-2.0
// The edges of the rules around article HTML and files, one file per rule.
const providersFrom = ['packages/providers/src/article-html.ts'];
const fileFrom = ['apps/api/src/article-file.ts'];

const videoAddresses = [
  'https://www.youtube.com/watch?v=dQw4w9WgXcQ', 'https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42', 'https://www.youtube.com/watch?t=1&v=dQw4w9WgXcQ',
  'https://www.youtube.com/watch?v=dQw4w9WgXcQ&v=aaaaaaaaaaa', 'https://www.youtube.com/watch?v=', 'https://www.youtube.com/watch?v=dQw4w9WgXc',
  'https://www.youtube.com/watch?v=dQw4w9WgXcQQ', 'https://www.youtube.com/watch?v=dQw4w9WgXc%51', 'https://www.youtube.com/watch?v=dQw4w9WgXc+',
  'https://www.youtube.com/watch?v=dQw4w9WgXc.', 'https://www.youtube.com/watch?v=dQw4w9WgXcé', 'https://www.youtube.com/watch/?v=dQw4w9WgXcQ',
  'https://www.youtube.com/Watch?v=dQw4w9WgXcQ', 'https://WWW.YOUTUBE.COM/watch?v=dQw4w9WgXcQ', 'https://www.youtube.com:443/watch?v=dQw4w9WgXcQ',
  'https://www.youtube.com:8443/watch?v=dQw4w9WgXcQ', 'https://user:pass@www.youtube.com/watch?v=dQw4w9WgXcQ', 'https://www.youtube.com./watch?v=dQw4w9WgXcQ',
  'https://youtube.com/watch?v=dQw4w9WgXcQ', 'https://m.youtube.com/watch?v=dQw4w9WgXcQ', 'https://music.youtube.com/watch?v=dQw4w9WgXcQ',
  'https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ', 'https://youtube.example.com/watch?v=dQw4w9WgXcQ', 'https://youtu.be/dQw4w9WgXcQ',
  'https://youtu.be/dQw4w9WgXcQ?t=42', 'https://youtu.be/dQw4w9WgXcQ/', 'https://youtu.be/', 'https://youtu.be/dQw4w9WgXc%51',
  'https://www.youtu.be/dQw4w9WgXcQ', 'https://youtube.com/shorts/dQw4w9WgXcQ', 'https://youtube.com/shorts/dQw4w9WgXcQ/', 'https://youtube.com/shorts/',
  'https://youtube.com/embed/dQw4w9WgXcQ?start=3', 'https://youtube.com/live/dQw4w9WgXcQ', 'https://youtube.com/v/dQw4w9WgXcQ',
  'https://youtube.com/channel/UC1234567890', 'https://youtube.com//embed/dQw4w9WgXcQ', 'http://www.youtube.com/watch?v=dQw4w9WgXcQ',
  'ftp://www.youtube.com/watch?v=dQw4w9WgXcQ', '//www.youtube.com/watch?v=dQw4w9WgXcQ', '//youtu.be/dQw4w9WgXcQ', 'www.youtube.com/watch?v=dQw4w9WgXcQ',
  ' https://youtu.be/dQw4w9WgXcQ ', 'https://youtu.be/dQw4w9\tWgXcQ', 'https://youtu.be/dQw4w9\nWgXcQ', 'https://you\ttu.be/dQw4w9WgXcQ',
  'javascript:alert(1)', 'https://www.youtube.com/watch', '', 'not an address', 'https://youtu.be/a_b-C_d-E_f', 'https://youtu.be/___________',
  'https://youtu.be/-----------', 'https://xn--youtub-cva.com/watch?v=dQw4w9WgXcQ', 'https://youtu.be/dQw4w9WgXcQ#t=1',
];

const frameTools = [
  { title: 'Calculator', html: '<b>x</b>', height: 300 },
  { title: 'Deposit "rate" & <more>', html: '<b>1 & 2</b>\r\n<i>{x}</i>', height: 120 },
  { title: '', html: '', height: 2000 },
  { title: 'Line\nbreak\rand\ttab', html: '<script>a = "</script>";</script>', height: 480 },
  { title: 'Ünïcödé 😀 ツール', html: '<p>«quotes» — 👩‍👩‍👧</p>', height: 999 },
  { title: "Apostrophe ' and backtick `", html: "<p onclick='x()'>&amp; &lt;</p>", height: 1 },
];

const escapeTexts = ['', 'plain', 'Salons & <no-shows> "now"', "it's", '&amp;', '<<>>', '"""', 'é 😀 東京', 'a\nb\tc', '&#10;'];

const nofollowRules = [
  { domain: 'slotwise.example.com', nofollowExternalLinks: false, followedDomains: [] },
  { domain: 'slotwise.example.com', nofollowExternalLinks: true, followedDomains: [] },
  { domain: 'Slotwise.Example.COM', nofollowExternalLinks: true, followedDomains: ['Followed.TEST', 'exämple.test', 'xn--bcher-kva.test', 'trailing.test.', ' spaced.test', 'www.www.test', ''] },
  { domain: 'bücher.test', nofollowExternalLinks: true, followedDomains: ['例え.テスト'] },
];
const nofollowAddresses = [
  'https://slotwise.example.com/a', 'https://www.slotwise.example.com/', 'https://blog.slotwise.example.com/a', 'https://xslotwise.example.com/',
  'https://slotwise.example.com.evil.test/', 'https://SLOTWISE.EXAMPLE.COM/', 'http://slotwise.example.com:8080/', 'https://example.com/',
  'https://followed.test/', 'https://a.followed.test/', 'https://xn--exmple-cua.test/', 'https://exämple.test/', 'https://sub.exämple.test/',
  'https://bücher.test/', 'https://xn--bcher-kva.test/', 'https://trailing.test/', 'https://trailing.test./', 'https://spaced.test/',
  'https://www.www.test/', 'https://www.test/', 'https://例え.テスト/', 'https://a.例え.テスト/', 'https://other.test/b?x=1&y=2', 'https://127.0.0.1/',
  'https://[::1]/', 'https://user@slotwise.example.com/',
];

const repositories = [' acme/website ', 'Acme/WebSite.io', 'acme/..', 'acme/.', 'acme/...', 'https://github.com/acme/website', 'acme', 'acme/website/x',
  '-acme/website', 'a/b', 'a'.repeat(39) + '/b', 'a'.repeat(40) + '/b', 'a/' + 'b'.repeat(100), 'a/' + 'b'.repeat(101), 'ac_me/website',
  'acme/web site', 'acme/wébsite', 'ACME/WEBSITE', 'acme/.github', 'acme/web-site_1.0', '', ' '];
const folders = ['/content/blog/', '', '   ', 'content/../secrets', '.git/hooks', 'content/.GIT', 'content\\blog', 'content//blog', 'a/./b',
  'docs/(group)/blog@2+x', 'content/blog post', 'content/blög', 'a'.repeat(300), 'a'.repeat(301), 'é'.repeat(300), 'é'.repeat(301),
  '😀'.repeat(150), '😀'.repeat(151), '/' + 'a'.repeat(300) + '/', '.hidden/x', '..', '.'];
const branches = ['main', ' main ', 'release/2026', '-main', '/main', '.main', 'main/', 'main.', 'main.lock', 'a..b', 'a//b', 'a/.b',
  'feature/x_y-z.1', 'main branch', 'mäin', 'a'.repeat(200), 'a'.repeat(201), '', 'a@{b}', 'a~1', 'a^', 'a:b', 'HEAD', 'a.lock/b'];
const slugs = [['content/blog', 'salon-no-shows', 'mdx'], ['', 'salon-no-shows', 'md'], ['a/b/c', 'x', 'md']];
const syncIds = [['salon-no-shows', '0b7e44c1-aaaa-bbbb-cccc-dddddddddddd'], ['a', 'short'], ['', '12345678']];

const datedFiles = [
  '---\ntitle: "A"\ndate: "2026-12-08T10:00:00.000Z"\n---\n\nBody', '---\ndate: "2026-12-08"\n---\n', '# no front matter', '', null,
  '---\ntitle: "A"\n---\n\ndate: "2026-12-08T10:00:00.000Z"', '---\ndate: 2026-12-08\n---\n', '---\ndate: "unclosed\n---\n',
  '---\ndate: "a \\"quoted\\" date"\n---\n', '---\ndate: "2026"\ndate: "2027"\n---\n', '---\r\ndate: "2026-12-08"\r\n---\r\n',
  ' ---\ndate: "2026-12-08"\n---\n', '---\n date: "2026-12-08"\n---\n', '---\ndate: "2026-12-08" \n---\n', '---\ndate: ""\n---\n',
  '---\ndate: "\\u00e9t\\u00e9"\n---\n', '---\n---\n', '---\ntitle: "x"\ndate: "2026-12-08"\n---', 'text\n---\ndate: "2026"\n---\n',
];

const blobs = ['', 'a', 'a\n', 'a\r\n', '\r', 'é', '😀', '\ufeffbom', '\u0000', 'line one\nline two\n', 'x'.repeat(70_000), '日本語のテキスト\n'];

// Content hashes take the draft as JSON text, so a number keeps the form it was sent in (1200.0, 1e3, -0).
const draftBase = { title: 'How to cut no-shows', slug: 'salon-no-shows', metaDescription: 'Reminders and deposits.', markdown: 'Intro.\n\n## Why\n', sources: [] };
const coverOf = (overrides = {}) => ({ source: 'commons', url: 'https://img.example.test/a.jpg', width: 1200, height: 800,
  page: 'https://img.example.test/wiki/File:A.jpg', title: 'A.jpg', license: 'CC BY 4.0', licenseUrl: null, creator: 'Lena Example',
  attributionRequired: true, credit: 'Photo: Lena Example', alt: 'A chair', ...overrides });
const hashDrafts = {
  'a draft without cover and tool': JSON.stringify(draftBase),
  'a draft with a null cover and a null tool keeps the same hash': JSON.stringify({ ...draftBase, cover: null, tool: null }),
  'two sources in their order': JSON.stringify({ ...draftBase, sources: ['https://a.example.test/', 'https://b.example.test/'] }),
  'two sources in the other order': JSON.stringify({ ...draftBase, sources: ['https://b.example.test/', 'https://a.example.test/'] }),
  'a cover': JSON.stringify({ ...draftBase, cover: coverOf() }),
  'a cover with its keys in the order the database gives': JSON.stringify({ ...draftBase,
    cover: Object.fromEntries(Object.entries(coverOf()).sort(([a], [b]) => a.length - b.length || (a < b ? -1 : 1))) }),
  'a cover with a key it does not know': JSON.stringify({ ...draftBase, cover: { ...coverOf(), extra: 'kept out' } }),
  'a cover without licenseUrl': JSON.stringify({ ...draftBase, cover: (({ licenseUrl: _gone, ...rest }) => rest)(coverOf()) }),
  'a cover with width written 1200.0': JSON.stringify({ ...draftBase, cover: coverOf() }).replace('"width":1200', '"width":1200.0'),
  'a cover with width written 1.2e3': JSON.stringify({ ...draftBase, cover: coverOf() }).replace('"width":1200', '"width":1.2e3'),
  'a cover with height written -0': JSON.stringify({ ...draftBase, cover: coverOf({ height: 0 }) }).replace('"height":0', '"height":-0'),
  'a mini-tool': JSON.stringify({ ...draftBase, tool: { title: 'Calculator', html: '<b>x</b>', height: 480 } }),
  'a mini-tool with its keys in another order and height 480.0': '{"title":"How to cut no-shows","slug":"salon-no-shows","metaDescription":"Reminders and deposits.","markdown":"Intro.\\n\\n## Why\\n","sources":[],"tool":{"height":480.0,"html":"<b>x</b>","title":"Calculator"}}',
  'a cover and a mini-tool': JSON.stringify({ ...draftBase, cover: coverOf(), tool: { title: 'Calculator', html: '<b>x</b>', height: 480 } }),
  'letters outside ASCII': JSON.stringify({ ...draftBase, title: 'Crème brûlée 東京 😀', markdown: 'Ünïcödé — «quotes» 👩‍👩‍👧\n' }),
  'control characters': JSON.stringify({ ...draftBase, title: 'Tab\there', markdown: 'NUL \u0000 BEL \u0007 DEL \u007f NEL \u0085 LS \u2028 PS \u2029 BOM \ufeff\r\n' }),
  'characters JSON writes as escapes': JSON.stringify({ ...draftBase, title: 'quote " backslash \\ slash / < > &', markdown: '\b\f\n\r\t\u001f' }),
  'an empty draft': JSON.stringify({ title: '', slug: '', metaDescription: '', markdown: '', sources: [] }),
};

function seededText(random, alphabet, longest) {
  return Array.from({ length: random.below(longest) }, () => random.pick(alphabet)).join('');
}

const mdxAlphabet = ['{', '}', '<', '>', '`', '``', '```', '````', '~~~', '~', 'a', ' ', '\n', '\n\n', '   ', '    ', 'js', '\\', '&', 'é', '😀', '\t'];
const blockAlphabet = ['Intro.', 'Two\nlines.', '## Heading', 'Title\n===', '- item', '1. item', '> quote', '```\ncode\n```', '~~~\ncode\n~~~',
  '    indented', 'https://www.youtube.com/watch?v=dQw4w9WgXcQ', '[Video](https://youtu.be/aaaaaaaaaaa)', 'See https://youtu.be/bbbbbbbbbbb here.',
  '<div>\nraw\n</div>', '***', '| a | b |\n|---|---|\n| 1 | 2 |', '[^1]: A note.', '[ref]: https://example.test', 'Text[^1].', '- [ ] task',
  '\t\ttabbed', 'Café 🙂 intro.', '<!-- c -->', '   \n', '\r\n', ''];

export async function edgeFiles(tools, { providers, links, files, write, each }) {
  await write('video-ids', providersFrom, (address) => {
    const id = providers.youtubeVideoId(address);
    if (id === null) return null;
    return { id, watch: providers.youtubeWatchAddress(id) };
  }, each(videoAddresses));
  await write('tool-frame', providersFrom, (tool) => ({ document: providers.toolDocument(tool.html),
    attributes: providers.toolFrameAttributes(tool), frame: providers.toolFrame(tool) }), each(frameTools));
  await write('escape-html', providersFrom, providers.escapeHtml, each(escapeTexts));
  await write('nofollow-rule', ['apps/api/src/external-links.ts', 'packages/providers/src/contracts.ts'], (rule, address) => {
    const nofollow = links.nofollowRule(rule, rule.domain);
    if (!nofollow) return null;
    return nofollow(new URL(address));
  }, nofollowRules.flatMap((rule) => nofollowAddresses.map((address) => ({ input: [rule, address] }))));

  const random = tools.seeded(3131);
  const offsets = [...blockAlphabet.map((block) => block + '\n\nAfter.'),
    ...Array.from({ length: 300 }, () => Array.from({ length: 1 + random.below(6) }, () => random.pick(blockAlphabet)).join(random.pick(['\n\n', '\n', '\n\n\n'])))];
  await write('tool-offset', providersFrom, providers.toolOffset, each([...new Set(offsets)]));
  const mdx = Array.from({ length: 400 }, () => seededText(random, mdxAlphabet, 24));
  await write('mdx-safe', fileFrom, files.mdxSafe, each([...new Set(mdx)]));

  const checks = await tools.old('apps/api/dist/article-checks.js');
  await write('content-hash', ['apps/api/src/article-checks.ts'], (text) => checks.articleHash(JSON.parse(text)),
    Object.entries(hashDrafts).map(([name, text]) => ({ name, input: [text] })));
  await write('git-id', fileFrom, files.gitBlobSha, each(blobs));

  const refused = (error) => error instanceof files.FileRuleError;
  const named = [
    ...repositories.map((value) => ({ input: ['checkedRepository', value] })),
    ...folders.map((value) => ({ input: ['checkedFolder', value] })),
    ...branches.map((value) => ({ input: ['checkedBranch', value] })),
    ...slugs.map((values) => ({ input: ['articlePath', ...values] })),
    ...syncIds.map((values) => ({ input: ['syncBranch', ...values] })),
  ];
  await write('file-names', fileFrom, (name, ...values) => files[name](...values), named, refused);
  await write('written-date', fileFrom, files.writtenDate, each(datedFiles));
}
