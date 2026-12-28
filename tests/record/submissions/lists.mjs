// SPDX-License-Identifier: Apache-2.0
// Thirty made-up Markdown lists, and what the old engine finds in each: its sections, where a new entry goes, and the
// lines that already name a product. The lists try what a port can get wrong: nested sections, code fences, wrapped lines,
// indented paragraphs, names outside Latin, accents, three bullets, line endings.

const entry = (name, address, words = 'Does one thing well.') => '[' + name + '](' + address + ') - ' + words;
const join = (lines) => lines.join('\n');

export const lists = [
  { name: 'two sections in order', text: join(['# Tools', '', '## Databases', '', '- [Alpha](https://github.com/a/alpha) - A.',
    '- [Mango](https://github.com/m/mango) - M.', '- [Zinc](https://github.com/z/zinc) - Z.', '', '## Search', '',
    '- [Beacon](https://github.com/b/beacon) - B.', '']) },
  { name: 'nested sections end at any heading', text: join(['## Data', '', '- [Delta](https://github.com/d/delta) - D.', '',
    '### Graphs', '', '- [Gamma](https://github.com/g/gamma) - G.', '- [Omega](https://github.com/o/omega) - O.', '',
    '#### Small graphs', '', '- [Tiny](https://github.com/t/tiny) - T.', '', '## Other', '', '- [Kilo](https://github.com/k/kilo) - K.']) },
  { name: 'nested items stay with their parent', text: join(['## Libraries', '', '- [Alpha](https://github.com/a/alpha) - A.',
    '  - [Alpha plugin](https://github.com/a/plugin) - Nested.', '    - [Deeper](https://github.com/a/deeper) - Deeper.',
    '- [Quartz](https://github.com/q/quartz) - Q.', '  * [Quartz star](https://github.com/q/star) - Another bullet.', '']) },
  { name: 'backtick fence with a longer closing fence', text: join(['## Tools', '', '- [Alpha](https://github.com/a/alpha) - A.', '',
    '```js', '- [Inside](https://github.com/i/inside) - Code.', '## Not a heading', '````', '',
    '- [Omega](https://github.com/o/omega) - O.', '']) },
  { name: 'fence that a shorter or other fence does not close', text: join(['## Tools', '', '- [Alpha](https://github.com/a/alpha) - A.',
    '', '````', '```', '~~~', '- [Inside](https://github.com/i/inside) - Code.', '```` not closed', '````', '',
    '- [Omega](https://github.com/o/omega) - O.', '']) },
  { name: 'tilde fence and a fence never closed', text: join(['## Tools', '', '- [Alpha](https://github.com/a/alpha) - A.', '',
    '~~~', '- [Inside](https://github.com/i/inside) - Code.', '~~~', '', '- [Beta](https://github.com/b/beta) - B.', '',
    '## Later', '', '- [Kilo](https://github.com/k/kilo) - K.', '', '```', '- [Lost](https://github.com/l/lost) - L.',
    '## Hidden heading', '- [Also lost](https://github.com/l/also) - L.']) },
  { name: 'wrapped lines belong to the item above', text: join(['## Tools', '', '- [Alpha](https://github.com/a/alpha) - A long',
    'description that wraps onto', 'a third line.', '- [Mango](https://github.com/m/mango) - M.', 'Wrapped too.', '',
    'A paragraph after the list.', '']) },
  { name: 'indented paragraphs of a loose list', text: join(['## Tools', '', '- [Alpha](https://github.com/a/alpha) - A.', '',
    '  More about Alpha.', '', '  ```sh', '  npx alpha', '', '  ```', '', '- [Delta](https://github.com/d/delta) - D.', '',
    '  More about Delta.', '', 'Text after the list.', '']) },
  { name: 'accents and case in the order', text: join(['## People', '', '- [Ábaco](https://abaco.example.com) - A.',
    '- [eclair](https://github.com/e/eclair) - E.', '- [Émile](https://emile.example.com) - E.', '- [Øre](https://ore.example.com) - O.',
    '- [Zebra](https://github.com/z/zebra) - Z.', '']) },
  { name: 'names outside Latin', text: join(['## 工具', '', '- [Альфа](https://alfa.example.ru) - Кириллица.',
    '- [Βήτα](https://beta.example.gr) - Ελληνικά.', '- [東京](https://tokyo.example.jp) - 日本語.', '- [Zulu](https://github.com/z/zulu) - Z.',
    '', '## Emoji 🚀', '', '- [🚀 Rocket](https://rocket.example.com) - R.', '']) },
  { name: 'labels without links', text: join(['## Plain', '', '- Alpha - First without a link.', '- Mango: second with a colon.',
    '- Zinc — third with a long dash.', '- **[Bold](https://github.com/b/bold)** - Bold link.', '- `code` name - In code.', '']) },
  { name: 'three bullets in one section', text: join(['## Mixed', '', '+ [Alpha](https://github.com/a/alpha) - A.',
    '- [Mango](https://github.com/m/mango) - M.', '* [Zinc](https://github.com/z/zinc) - Z.', '']) },
  { name: 'items indented at the top level', text: join(['## Indented', '', '  - [Alpha](https://github.com/a/alpha) - A.',
    '  - [Mango](https://github.com/m/mango) - M.', '    - [Mango child](https://github.com/m/child) - C.', '']) },
  { name: 'Windows line endings', text: ['## Tools', '', '- [Alpha](https://github.com/a/alpha) - A.',
    '- [Zinc](https://github.com/z/zinc) - Z.', ''].join('\r\n') },
  { name: 'headings with closing signs and links', text: join(['## [Data stores](#data-stores) ##', '',
    '- [Alpha](https://github.com/a/alpha) - A.', '', '### Tools & Helpers ###', '', '- [Beta](https://github.com/b/beta) - B.', '',
    '##No space is no heading', '', '- [Gamma](https://github.com/g/gamma) - G.', '']) },
  { name: 'two sections with the same words', text: join(['## Tools', '', '- [Alpha](https://github.com/a/alpha) - A.', '', '## TOOLS!',
    '', '- [Beta](https://github.com/b/beta) - B.', '']) },
  { name: 'an empty section next to a full one', text: join(['## Empty', '', 'Nothing here yet.', '', '## Full', '',
    '- [Alpha](https://github.com/a/alpha) - A.', '']) },
  { name: 'no headings at all', text: join(['- [Alpha](https://github.com/a/alpha) - A.', '- [Mango](https://github.com/m/mango) - M.',
    '- [Zinc](https://github.com/z/zinc) - Z.']) },
  { name: 'underlined headings are not sections', text: join(['Tools', '=====', '', '- [Alpha](https://github.com/a/alpha) - A.', '',
    'More', '----', '', '- [Mango](https://github.com/m/mango) - M.', '']) },
  { name: 'a table and a comment around the items', text: join(['## Tools', '', '| Name | Link |', '| --- | --- |',
    '| Alpha | https://github.com/a/alpha |', '', '<!-- - [Hidden](https://github.com/h/hidden) - H. -->',
    '- [Mango](https://github.com/m/mango) - M.', '']) },
  { name: 'section with nested items only', text: join(['## Outer', '', '  - [Inner](https://github.com/i/inner) - I.',
    '    - [Innermost](https://github.com/i/most) - M.', '']) },
  { name: 'sort words with numbers and signs', text: join(['## Numbers', '', '- [1Password Tools](https://example.com/1p) - One.',
    '- [42 Things](https://github.com/f/42) - Two.', '- [_underscore](https://github.com/u/under) - Three.',
    '- [a11y kit](https://github.com/a/a11y) - Four.', '- [Zed](https://github.com/z/zed) - Five.', '']) },
  { name: 'the product is there in several forms', text: join(['## Tools', '',
    '- [Pg Bridge Fork](https://github.com/example-org/pg-bridge-fork) - A fork.', '- [Other](https://GitHub.com/Example-Org/pg-bridge.git) - Old address.',
    '- [pg bridge](https://pg.example.com) - Same name.', '- [Site](http://www.pg-bridge.example.com/) - Website.',
    '- [Docs](https://pg-bridge.example.com/docs) - A page below the site.', '']) },
  { name: 'a long list to append to', text: join(['## Many', '', ...Array.from({ length: 40 }, (_, index) =>
    '- ' + entry('Item ' + String(index + 1).padStart(2, '0'), 'https://github.com/many/item-' + (index + 1))), '']) },
  { name: 'a file without a final line ending', text: join(['## Tools', '', '- [Alpha](https://github.com/a/alpha) - A.',
    '- [Mango](https://github.com/m/mango) - M.']) },
  { name: 'blank lines inside a tight list', text: join(['## Tools', '', '- [Alpha](https://github.com/a/alpha) - A.', '', '',
    '- [Mango](https://github.com/m/mango) - M.', '', '## Next', '', '- [Zinc](https://github.com/z/zinc) - Z.', '']) },
  { name: 'tabs before items and in headings', text: join(['##\tTabbed', '', '\t- [Alpha](https://github.com/a/alpha) - A.',
    '\t- [Mango](https://github.com/m/mango) - M.', '', '## Spaces', '', '- [Zinc](https://github.com/z/zinc) - Z.', '']) },
  { name: 'contents that link to every section', text: join(['# Awesome Things', '', '## Contents', '', '- [Apps](#apps)',
    '- [Libraries](#libraries)', '', '## Apps', '', '- [Alpha](https://github.com/a/alpha) - A.', '', '## Libraries', '',
    '- [Beta](https://github.com/b/beta) - B.', '']) },
  { name: 'a heading of level seven is text', text: join(['####### Seven', '', '- [Alpha](https://github.com/a/alpha) - A.', '',
    '###### Six', '', '- [Beta](https://github.com/b/beta) - B.', '']) },
  { name: 'items whose words begin with the same letters', text: join(['## Close', '', '- [Pg](https://github.com/p/pg) - P.',
    '- [Pg Admin](https://github.com/p/admin) - P.', '- [Pg Bridge](https://github.com/p/other-bridge) - Another one.',
    '- [Pg-Bouncer](https://github.com/p/bouncer) - P.', '- [Pgx](https://github.com/p/pgx) - P.', '']) },
];

const placements = [
  { section: null, ordering: 'alphabetical', sortKey: 'Pg Bridge' },
  { section: null, ordering: 'append', sortKey: 'Pg Bridge' },
];

// Questions to `insertEntry` for one list: every section it offers, by its own words and by other case and signs, both
// orders, sort words that land first, in the middle and last, and a section the list lacks.
export function insertions(list, sections) {
  const line = entry('Pg Bridge', 'https://github.com/example-org/pg-bridge');
  const asked = [];
  const words = ['Aardvark', 'Pg Bridge', 'Émile', 'zzz', '数据桥'];
  for (const placement of placements) asked.push([list.text, line, placement]);
  for (const section of sections) {
    for (const sortKey of words) asked.push([list.text, line, { section: section.heading, ordering: 'alphabetical', sortKey }]);
    asked.push([list.text, line, { section: section.heading, ordering: 'append', sortKey: 'Pg Bridge' }]);
    asked.push([list.text, line, { section: ' ' + section.heading.toUpperCase() + '!', ordering: 'alphabetical', sortKey: 'Pg Bridge' }]);
  }
  asked.push([list.text, line, { section: 'Nowhere', ordering: 'append', sortKey: 'Pg Bridge' }]);
  return asked;
}

export const products = [
  { name: 'Pg Bridge', repositoryUrl: 'https://github.com/example-org/pg-bridge', websiteUrl: 'https://pg-bridge.example.com' },
  { name: 'Alpha', repositoryUrl: null, websiteUrl: null },
  { name: 'Nothing', repositoryUrl: 'https://github.com/example-org/pg', websiteUrl: null },
  { name: '  ALPHA  ', repositoryUrl: 'https://github.com/a/alpha/', websiteUrl: 'https://www.alpha.example.com' },
  { name: 'Mango', repositoryUrl: 'HTTPS://GITHUB.COM/M/MANGO.git', websiteUrl: 'mango' },
];

// The two repairs of T1220a. The old answers below are the defects: the port answers otherwise, and its test says how.
export const repairs = {
  existing: [
    { note: 'x.ai is found inside max.ai', input: ['- [Max](https://max.ai) - Another product.', { name: 'X', repositoryUrl: null, websiteUrl: 'https://x.ai' }] },
    { note: 'an address before a full stop is missed', input: ['- See https://x.ai. It is the product.', { name: 'X', repositoryUrl: null, websiteUrl: 'https://x.ai' }] },
    { note: 'only the first place of a line is tried, so a second address is missed', input: ['- [Aim](https://x.aim) and [X](https://x.ai) - Two links.', { name: 'Y', repositoryUrl: null, websiteUrl: 'https://x.ai' }] },
  ],
  endings: [
    { note: 'mixed endings: every line gets the first kind found', input: ['## Tools\r\n\r\n- [Alpha](https://github.com/a/alpha) - A.\n- [Zinc](https://github.com/z/zinc) - Z.\n',
      entry('Pg Bridge', 'https://github.com/example-org/pg-bridge'), { section: 'Tools', ordering: 'alphabetical', sortKey: 'Pg Bridge' }] },
    { note: 'mixed endings: a file that is mostly LF', input: ['## Tools\n\n- [Alpha](https://github.com/a/alpha) - A.\r\n- [Zinc](https://github.com/z/zinc) - Z.\n\n## Other\n\n- [Kilo](https://github.com/k/kilo) - K.\n',
      entry('Pg Bridge', 'https://github.com/example-org/pg-bridge'), { section: 'Tools', ordering: 'append', sortKey: 'Pg Bridge' }] },
  ],
};
