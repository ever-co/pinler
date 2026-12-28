// SPDX-License-Identifier: Apache-2.0
// Made-up pages for what the old code reads in a page: the ways to reach whoever runs it
// (`packages/providers/src/contact-points.ts`), its visible text (`story-reader.ts:59-68`) and its text lines
// (`page-text.ts`). Thirty of them are broken in the ways real pages are, so a reader with other rules of HTML5 differs.

const contactFile = 'packages/providers/src/contact-points.ts';
const storyFile = 'packages/providers/src/story-reader.ts';
const pageTextFile = 'packages/providers/src/page-text.ts';
export const providersIndex = 'packages/providers/dist/index.js';
export const providerSources = { contactPoints: contactFile, isRoleAddress: contactFile, visibleText: storyFile };

const page = 'https://salon-notes.example.org/best-booking-apps';

const linkedData = (value) => '<script type="application/ld+json">' + JSON.stringify(value) + '</script>';
const nested = (depth) => {
  let node = { '@type': 'Article', author: { '@type': 'Person', name: 'Deep Writer ' + depth } };
  for (let level = 0; level < depth; level += 1) node = { '@type': 'Thing', part: node };
  return node;
};

const wellFormed = [
  ['an article with every kind', `<!doctype html><html lang="en"><head><title>Best apps</title>
<meta name="author" content="Tomas Brandt">
${linkedData({ '@context': 'https://schema.org', '@graph': [{ '@type': 'Article', author: [{ '@type': 'Person', name: 'Tomas Brandt',
    url: 'https://salon-notes.example.org/authors/tomas' }, 'Ana Lind'] }] })}
</head><body><nav><a href="/about">About</a> <a href="https://www.salon-notes.example.org/contact-us">Contact us</a></nav>
<article><p>By <a rel="author" href="/authors/tomas">Tomas Brandt</a></p>
<p>Tips? Write to <a href="mailto:Desk@Salon-Notes.example.org?subject=Hi">the desk</a> or tips@salon-notes.example.org.</p>
<img src="/logo@2x.png" alt=""><p>logo@2x.png and noreply@salon-notes.example.org are no addresses.</p>
<a href="https://other.example.net/contact">Their contact page</a></article></body></html>`],
  ['nothing to reach', '<html><body><p>Nothing here.</p></body></html>'],
  ['a mailto that cannot be read', '<a href="mailto:%E0%A4%A">x</a><a href="mailto:">y</a><a href="MAILTO:Ed@Example.org">Ed</a>'],
  ['a mailto with two addresses', '<a href="mailto:a@example.org,b@example.org">both</a>'],
  ['an encoded at sign', '<a href="mailto:tomas%40salon-notes.example.org">tomas@salon-notes.example.org</a>'],
  ['a label equal to the address', '<a href="mailto:ana@example.org">ANA@example.org</a>'],
  ['a label that is a link', '<a href="mailto:ana@example.org">https://example.org</a>'],
  ['a label of one letter', '<a href="mailto:ana@example.org">A</a>'],
  ['a label of 81 characters', '<a href="mailto:ana@example.org">' + 'n'.repeat(81) + '</a>'],
  ['a label of 80 characters', '<a href="mailto:ana@example.org">' + 'n'.repeat(80) + '</a>'],
  ['the contact page is the page itself', '<a href="/best-booking-apps">Contact</a>'],
  ['a contact page by its words', '<a href="/write-for-us">Write for us</a><a href="/team">Get in touch</a>'],
  ['a contact path wins over contact words', '<a href="/pitch">Pitch us</a><a href="/kontakt">Team</a>'],
  ['a contact page on another site', '<a href="https://other.example.net/contact">Contact</a>'],
  ['a contact page on www of the same site', '<a href="https://WWW.salon-notes.example.org/Contact#form">Reach</a>'],
  ['contact words in six languages', '<a href="/x">Contacto</a><a href="/y">contatti</a><a href="/z">Submit a tip</a>'],
  ['blocks keep addresses apart', '<ul><li>Contact</li><li>desk@salon-notes.example.org</li><li>Phone</li></ul>'
    + '<table><tr><td>Tips</td><td>tips@salon-notes.example.org</td></tr></table><p>Write to<br>tomas@salon-notes.example.org</p>'],
  ['thirteen addresses at most', Array.from({ length: 16 }, (_, index) => '<p>writer' + index + '@example.org</p>').join('')],
  ['a crowd of authors', linkedData({ '@type': 'Article', author: Array.from({ length: 25 }, (_, index) => ({ '@type': 'Person',
    name: 'Writer ' + index, url: '/authors/' + index })) }) + '<a href="/contact">Contact</a><a href="mailto:desk@example.org">Desk</a>'],
  ['authors of listed products are not the page\'s', linkedData({ '@graph': [{ '@type': 'WebPage', mainEntity: { '@type': 'Article',
    author: { '@type': 'Person', name: 'Tomas Brandt' } } }, { '@type': 'ItemList', itemListElement: [{ '@type': 'ListItem',
    item: { '@type': 'Product', review: { '@type': 'Review', author: { name: 'Reviewer One' } } } }] }] })
    + linkedData({ '@type': 'Review', author: 'Ana Lind' })],
  ['a creator and a report', linkedData({ '@type': ['Thing', 'Report'], creator: { name: 'Ana Lind', url: 'mailto:x@y.org' } })],
  ['structured data six levels deep', linkedData(nested(4))],
  ['structured data seven levels deep', linkedData(nested(7))],
  ['a type with parameters', '<script type="Application/LD+JSON; charset=utf-8">{"@type":"Article","author":"Ana Lind"}</script>'],
  ['an author block with a name inside', '<div itemprop="author"><span itemprop="name" content="Ana Lind">A. Lind</span> wrote</div>'
    + '<div itemprop="author">  Tomas   Brandt </div>'],
  ['shared mailboxes', ['admin', 'press', 'hello', 'info', 'tips', 'writers', 'news', 'sales', 'Editor+x', 'dana']
    .map((name) => '<p>' + name + '@example.org</p>').join('')],
  ['image names and no-reply', '<p>logo@2x.png icon@3x.webp a@b.css no-reply@example.org noreply-x@example.org real@example.org</p>'],
  ['addresses in hidden parts', '<script>x@example.org</script><style>y@example.org{}</style><noscript>z@example.org</noscript>'
    + '<template>t@example.org</template><svg><text>s@example.org</text></svg><p>p@example.org</p>'],
  ['a meta author in capitals', '<META NAME="Author" CONTENT="Ana Lind"><meta name="AUTHOR" content="x">'],
  ['an address outside ASCII', '<p>rédaction@exemple.test and ana@exämple.test and 用户@例子.测试</p>'],
];

const broken = [
  ['no closing tags', '<html><body><p>Write to desk@example.org<p>or <a href="mailto:ana@example.org">Ana'],
  ['an attribute left open', '<a href="mailto:ana@example.org>Ana</a><p>desk@example.org</p>'],
  ['a link inside a link', '<a href="/contact">Contact <a href="mailto:ana@example.org">Ana</a></a>'],
  ['a table without rows', '<table><td>desk@example.org</td><td>tips@example.org</td></table>'],
  ['a paragraph inside a table', '<table><p>ana@example.org</p><tr><td>desk@example.org</td></tr></table>'],
  ['a script that writes a closing tag', '<script>document.write("</scr" + "ipt>x@example.org")</script><p>y@example.org</p>'],
  ['a comment around an address', '<!-- hidden@example.org --><p>shown@example.org</p>'],
  ['a comment left open', '<p>first@example.org</p><!-- never closed <p>second@example.org</p>'],
  ['a CDATA block', '<p><![CDATA[cdata@example.org]]></p><p>after@example.org</p>'],
  ['a byte order mark first', '﻿<p>bom@example.org</p>'],
  ['tags in capitals and mixed case', '<P>Write To <A HREF="MailTo:Ana@Example.ORG">Ana</A></P>'],
  ['entities inside an address', '<p>ana&#64;example.org and desk&#x40;example.org and tips&commat;example.org</p>'],
  ['an address split by a tag', '<p>ana@<b>example.org</b> and desk@exam<span>ple.org</span></p>'],
  ['an unquoted href', '<a href=mailto:ana@example.org>Ana</a><a href=/contact>Contact</a>'],
  ['a href with spaces around it', '<a href="  mailto:ana@example.org  ">Ana</a><a href=" /contact ">Contact</a>'],
  ['two body elements', '<body><p>one@example.org</p></body><body><p>two@example.org</p></body>'],
  ['text after the html end', '<html><body><p>in@example.org</p></body></html><p>after@example.org</p>'],
  ['a head with body content', '<head><p>head@example.org</p><title>x</title></head>'],
  ['a select that swallows text', '<select><option>opt@example.org</select><p>after@example.org</p>'],
  ['a textarea that holds markup', '<textarea><p>area@example.org</p></textarea><p>out@example.org</p>'],
  ['a title that holds markup', '<title><p>title@example.org</p></title><p>body@example.org</p>'],
  ['an iframe and an object', '<iframe>frame@example.org</iframe><object>obj@example.org</object>'],
  ['broken structured data', '<script type="application/ld+json">{ not json</script>'
    + '<script type="application/ld+json">{"@type":"Article","author":"Ana Lind"}</script>'],
  ['structured data with a trailing comma', '<script type="application/ld+json">{"@type":"Article","author":"Ana",}</script>'],
  ['an empty structured block', '<script type="application/ld+json"></script><script type="application/ld+json">null</script>'],
  ['a list item outside a list', '<li>one@example.org<li>two@example.org</li><dd>three@example.org<dt>four@example.org'],
  ['a form that is never closed', '<form><input value="in@example.org"><p>form@example.org</p>'],
  ['an svg left open', '<svg><text>svg@example.org</text><p>after@example.org</p>'],
  ['a br closing tag', '<p>first@example.org</br>second@example.org</p>'],
  ['nothing but text', 'just text with ana@example.org and a contact word'],
];

const visible = [
  ['a page without paragraphs', '<html><body><nav>Home</nav><div class="entry">The <b>nine</b> apps.</div><script>x</script></body></html>'],
  ['an article and a block after it', '<article><p>Story text.</p></article><div>Other text.</div>'],
  ['headers and footers of the site and of the article', '<body><header><a href="/">Salon Weekly</a></header><article><header>'
    + '<h1>The 9 best apps</h1></header><p>Intro.</p><h4>Chairbook</h4><table><tr><td>Price</td><td>Free</td></tr></table>'
    + '<ul><li>Fast</li><li>Simple</li></ul><footer>By Ana</footer></article><aside>Newsletter</aside><footer>Copyright</footer></body>'],
  ['a header inside main', '<main><header>Kept header</header><p>Body</p></main><header>Site header</header>'],
  ['hidden parts', '<p>Shown</p><form>Form text</form><button>Press</button><iframe>Frame</iframe><nav>Menu</nav>'],
  ['spaces and empty lines', '<p>  a   b  </p><p>   </p><div>\n\n c \n d \n</div>'],
  ['a break inside a line', '<p>one<br>two<br/>three</p>'],
  ['no body element', 'Just text, no tags.'],
  ['non-Latin text', '<p>Салон и запись</p><p>美容院の予約</p><p>مرحبا 😀</p>'],
  ['an empty page', ''],
];

// Lines of about 1,000 characters, so the cut at 24,000 lands near a line end.
function longPage(lines, length) {
  return '<body>' + Array.from({ length: lines }, (_, index) => '<p>' + String(index).padStart(4, '0') + ' '
    + 'w'.repeat(length - 5) + '</p>').join('') + '</body>';
}

const textLineCases = ['a\n  b  \n\n c\td ', '', '\n\n', 'one line', 'x\r\ny', '    spaced   out  '];

export async function pageRules(tools, book) {
  const providers = await tools.old(providersIndex);
  for (const [note, html] of wellFormed) await book.run('contact-points', contactFile, providers.contactPoints, [html, page], { note });
  for (const [note, html] of broken) {
    await book.run('contact-points', contactFile, providers.contactPoints, [html, page], { note: 'broken: ' + note });
    await book.run('visible-text', storyFile, providers.visibleText, [html], { note: 'broken: ' + note });
  }
  if (broken.length !== 30) throw new Error('There are ' + broken.length + ' broken pages, not 30.');
  for (const address of ['https://salon-notes.example.org/contact', 'https://www.salon-notes.example.org/x', 'http://salon-notes.example.org/']) {
    await book.run('contact-points', contactFile, providers.contactPoints, ['<a href="/contact">Contact</a><a href="/kontakt-us">K</a>',
      address], { note: 'the page address decides the site' });
  }
  const names = ['admin', 'ads', 'advertise', 'advertising', 'contact', 'contacts', 'content', 'editor', 'editorial', 'editors',
    'enquiries', 'enquiry', 'feedback', 'general', 'hello', 'help', 'hi', 'info', 'inquiries', 'mail', 'marketing', 'media', 'news',
    'newsroom', 'office', 'partners', 'partnerships', 'pr', 'press', 'sales', 'studio', 'submissions', 'support', 'team', 'tips',
    'webmaster', 'write', 'writers', 'dana', 'noreply', 'Press', 'press+salons', 'editor.desk', 'infos', 'p.r'];
  for (const name of names) await book.run('is-role-address', contactFile, providers.isRoleAddress, [name + '@example.org']);
  await book.run('is-role-address', contactFile, providers.isRoleAddress, ['no-at-sign']);
  for (const [note, html] of visible) await book.run('visible-text', storyFile, providers.visibleText, [html], { note });
  for (const [lines, length] of [[24, 1000], [25, 1000], [30, 998], [1, 24_001], [1, 24_000]]) {
    const note = lines + ' lines of ' + length + ' characters, at the cut of 24,000';
    await book.run('visible-text', storyFile, providers.visibleText, [longPage(lines, length)], { note });
  }
  const { textLines } = await tools.old('packages/providers/dist/page-text.js');
  for (const text of textLineCases) await book.run('text-lines', pageTextFile, textLines, [text]);
}
