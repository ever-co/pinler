// SPDX-License-Identifier: Apache-2.0
// 200 made-up long articles, the same in every run, with every construct an article can hold: headings of both kinds,
// lists in lists, tasks, quotes in quotes, fenced and indented code, tables, notes, links of every kind and scheme,
// raw HTML, entities, video lines, braces and angle brackets, other scripts, line breaks of three kinds.
const domain = 'slotwise.example.com';
const videoIds = ['dQw4w9WgXcQ', 'aaaaaaaaaaa', 'A1b2C3d4E5f', 'x_y-z_0123A', 'ZZZZZZZZZZZ'];
const videoLines = [
  (id) => 'https://www.youtube.com/watch?v=' + id,
  (id) => 'https://www.youtube.com/watch?v=' + id + '&t=42',
  (id) => 'https://youtu.be/' + id,
  (id) => 'https://m.youtube.com/shorts/' + id,
  (id) => 'https://youtube.com/embed/' + id,
  (id) => 'http://www.youtube.com/live/' + id,
  (id) => '[Salon <tips> "video" & more](https://youtu.be/' + id + ')',
  (id) => '[Watch the demo](https://www.youtube.com/watch?v=' + id + '&list=PL1)',
  (id) => '<https://youtu.be/' + id + '>',
  (id) => 'https://youtu.be/' + id.slice(1),
  (id) => 'https://www.youtube.com/channel/' + id,
  (id) => 'https://video.example.test/watch?v=' + id,
  (id) => 'See https://youtu.be/' + id + ' here.',
  (id) => '//www.youtube.com/watch?v=' + id,
  (id) => '[](https://youtu.be/' + id + ')',
];
const links = [
  '[our pricing](https://' + domain + '/pricing)', '[the blog](https://blog.' + domain + '/a?b=1&c=2)', '[a partner](https://partner.test/p)',
  '[a guide](http://guides.example.org/x "Title")', '[near](/pricing)', '[section](#why)', '[mail](mailto:team@' + domain + ')',
  '[bare](//third.test/c)', '[phone](tel:+15550100)', '[bad](javascript:alert(1))', 'https://fourth.test/d', 'www.fifth.test/e',
  '<https://sixth.test/f>', '<team@' + domain + '>', '[ref link][guide]', '[guide]', '![a chair](https://img.example.test/chair.png)',
  '[café](https://exämple.test/café)', '[idn](https://xn--exmple-cua.test/)', '[upper](HTTPS://UPPER.TEST/Path)', '[spaced](<https://spaced.test/a b>)',
  '[port](https://' + domain + ':8443/a)', '[www](https://www.' + domain + '/)', '[followed](https://followed.test/a)', '[sub followed](https://a.followed.test/)',
  '[deep](https://partner.test/a/b/c?x=%20y#frag)', '[ftp](ftp://files.test/a)', '[data](data:text/plain,hi)', 'user@mail.example.test',
  '[nested [brackets]](https://brackets.test/)', '[parens](https://parens.test/a_(b))', '[emoji](https://emoji.test/😀)',
];
const words = ['salon', 'booking', 'deposit', 'no-show', 'reminder', 'client', 'calendar', 'stylist', 'slot', 'price', 'team', 'week',
  'chair', 'message', 'policy', 'refund', 'colour', 'appointment', 'walk-in', 'review'];
const otherScripts = ['Салон красоты и записи', 'Ελληνικό κομμωτήριο', 'صالون تجميل في المدينة', 'מספרה בעיר', '美容院の予約と無断キャンセル',
  '美发店预约', '미용실 예약 관리', 'हिन्दी में सैलून', 'Crème brûlée & café', 'Straße und Öl', 'İstanbul kuaförü', '😀 Smile 👩‍👩‍👧 family'];
const inlines = ['**strong**', '*emphasis*', '_under_', '***both***', '~~struck~~', '~one tilde~', '`code {x} <y>`', '``a ` b``', 'a\\*b',
  '&amp; &copy; &#35; &#x22; &nbsp; &bogus;', '{slot}', '<b>raw</b>', '<span onclick="x()">raw</span>', '1 < 2 > 0', 'a & b',
  'trailing  \nbreak', 'back\\\nslash', '[^1]', '[^note]', 'Hash # inside', '10% off', '$40 deposit', '3 million', 'x_y_z', '*a **b** c*'];

function sentence(random) {
  const count = 3 + random.below(7);
  const parts = Array.from({ length: count }, () => {
    const roll = random.below(20);
    if (roll < 2) return random.pick(links);
    if (roll < 4) return random.pick(inlines);
    if (roll < 5) return random.pick(otherScripts);
    return random.pick(words);
  });
  const text = parts.join(' ');
  return text[0].toUpperCase() + text.slice(1) + random.pick(['.', '!', '?', '.', ':', '']);
}

function paragraph(random) {
  const lines = Array.from({ length: 1 + random.below(2) }, () => sentence(random));
  return lines.join(random.pick(['\n', ' ', '\n']));
}

function list(random, depth = 0) {
  const ordered = random.below(3) === 0;
  const marker = ordered ? (index) => (index + 1) + random.pick(['.', ')']) : () => random.pick(['-', '*', '+']);
  const loose = random.below(3) === 0;
  const items = Array.from({ length: 2 + random.below(4) }, (_, index) => {
    const task = !ordered && random.below(4) === 0 ? random.pick(['[ ] ', '[x] ', '[X] ']) : '';
    let item = marker(index) + ' ' + task + sentence(random);
    if (depth < 2 && random.below(5) === 0) {
      const inner = list(random, depth + 1).split('\n').map((line) => (line ? '   ' + line : line)).join('\n');
      item += '\n' + inner;
    }
    return item;
  });
  return items.join(loose ? '\n\n' : '\n');
}

function quote(random) {
  const inner = random.below(3) === 0 ? '> ' + sentence(random) + '\n>\n> > ' + sentence(random) : '> ' + sentence(random);
  return inner + (random.below(2) ? '\n' + sentence(random) : '');
}

function code(random) {
  const body = ['const price = { slot: 40 } < 50;', 'if (a && b) { return "<b>"; }', '{{name}} and </p> and <script>', '---',
    '```', '~~~', 'plain words', '\tTabbed line'];
  const lines = Array.from({ length: 1 + random.below(4) }, () => random.pick(body)).join('\n');
  const kind = random.below(5);
  if (kind === 0) return lines.split('\n').map((line) => '    ' + line).join('\n');
  if (kind === 1) return '~~~' + random.pick(['', ' js', ' md']) + '\n' + lines.replaceAll('~~~', 'x~~') + '\n~~~';
  if (kind === 2) return '````md\n```\n' + lines + '\n```\n````';
  return '```' + random.pick(['', 'js', 'ts {1,3}', 'html']) + '\n' + lines.replaceAll('```', 'x``') + '\n```';
}

function table(random) {
  const columns = 2 + random.below(3);
  const align = Array.from({ length: columns }, () => random.pick(['---', ':--', '--:', ':-:']));
  const row = () => '| ' + Array.from({ length: columns }, () => random.pick([...words, '`a|b`', 'a \\| b', '**x**', '{y}', ''])).join(' | ') + ' |';
  return [row(), '|' + align.join('|') + '|', ...Array.from({ length: 1 + random.below(4) }, row)].join('\n');
}

function heading(random) {
  const text = sentence(random).replace(/[.!?:]$/, '');
  if (random.below(5) === 0) return text + '\n' + random.pick(['===', '---', '=']);
  return '#'.repeat(1 + random.below(6)) + ' ' + text + random.pick(['', '', ' ##', ' {#id}']);
}

const blocks = [
  [12, paragraph], [3, list], [2, quote], [2, code], [1, table], [3, heading],
  [1, () => random => random.pick(['***', '---', '___', '* * *'])],
  [1, () => random => '<div class="note">\n' + sentence(random) + '\n</div>'],
  [1, () => random => '[guide]: https://guides.example.org/g "The guide"\n[^1]: A note with ' + sentence(random)],
  [1, () => random => '[^note]: ' + sentence(random) + '\n\n    Second paragraph of the note.'],
  [1, () => random => '<!-- a comment {x} -->'],
];

function block(random) {
  const total = blocks.reduce((sum, [weight]) => sum + weight, 0);
  let roll = random.below(total);
  for (const [weight, make] of blocks) {
    if (roll < weight) {
      const made = make(random);
      return typeof made === 'function' ? made(random) : made;
    }
    roll -= weight;
  }
  return paragraph(random);
}

function videoBlock(random) {
  return random.pick(videoLines)(random.pick(videoIds));
}

function markdownOf(random, index) {
  const count = 7 + random.below(9);
  const parts = [];
  const opening = index % 5;
  if (opening === 1) parts.push(videoBlock(random));
  if (opening === 2) parts.push(heading(random));
  if (opening === 3) parts.push(code(random));
  if (opening === 4) parts.push(list(random));
  // Every 25th article has no paragraph directly in it, so its mini-tool comes first.
  const withoutParagraphs = index % 25 === 0;
  for (let made = 0; made < count; made += 1) {
    if (withoutParagraphs) parts.push(random.pick([heading, table, code, quote, list])(random));
    else parts.push(random.below(8) === 0 ? videoBlock(random) : block(random));
  }
  const joined = parts.join(random.pick(['\n\n', '\n\n', '\n\n\n', '\n  \n']));
  const ending = index % 7;
  let markdown = joined;
  if (ending === 1) markdown = joined.replaceAll('\n', '\r\n');
  if (ending === 2) markdown = joined.replaceAll('\n', '\r');
  if (ending === 3) markdown = '\n\n' + joined + '\n\n\n';
  if (ending === 4) markdown = '\ufeff' + joined;
  if (ending === 5) markdown = '\u00a0\u3000' + joined + '\u2028';
  return markdown;
}

const tools = [
  { title: 'No-show "cost" calculator', height: 520,
    html: '<style>p{color:red}</style><p id="out"></p><script>document.getElementById("out").textContent = 1 < 2 && "yes";</script>' },
  { title: 'Deposit & {rate}', height: 120, html: '<b>1 & 2</b>\r\n<i>{x}</i>\n\n<script>let a = `a\n${1}`;</script>' },
  { title: 'Ünïcödé 😀 ツール', height: 2000, html: '<p>Tab\there</p><p>«quotes» — </p>' },
];

const covers = [
  null,
  { source: 'commons', url: 'https://img.example.test/thumb/Salon%20chair.jpg', width: 1200, height: 800, page: 'https://img.example.test/wiki/File:Salon_chair.jpg',
    title: 'Salon chair.jpg', license: 'CC BY-SA 4.0', licenseUrl: 'https://creativecommons.org/licenses/by-sa/4.0', creator: 'Lena Example',
    attributionRequired: true, credit: 'Photo: Lena Example, CC BY-SA 4.0', alt: 'An empty "salon" chair' },
  { source: 'commons', url: 'https://img.example.test/a.png', width: 1200, height: 675, page: 'https://img.example.test/wiki/File:A.png',
    title: 'A.png', license: 'Public domain', licenseUrl: null, creator: null, attributionRequired: false, credit: 'Public domain', alt: 'Chaise {vide} <ici>' },
];

const languages = ['en', 'en-US', 'de', 'fr', 'ja', 'ru', 'ar'];

// The articles with the fields their files take. `rule` is the project's choice of nofollow links.
export function madeUpArticles(seeded) {
  const random = seeded(31);
  return Array.from({ length: 200 }, (_, index) => {
    const markdown = markdownOf(random, index);
    const title = Array.from(sentence(random)).slice(0, 120).join('');
    return {
      name: 'article ' + (index + 1),
      fields: {
        title, description: sentence(random), slug: 'article-' + (index + 1), language: languages[index % languages.length],
        date: new Date(Date.UTC(2026, 0, 1 + index, 9, index % 60)).toISOString(),
        updated: index % 3 === 0 ? new Date(Date.UTC(2026, 6, 1 + (index % 28), 12)).toISOString() : null,
        url: index % 4 === 0 ? null : 'https://' + domain + '/blog/article-' + (index + 1),
        cover: covers[index % covers.length], markdown, tool: tools[index % tools.length],
      },
      rule: { domain, nofollowExternalLinks: true, followedDomains: index % 2 ? ['followed.test', 'Exämple.test'] : [] },
    };
  });
}
