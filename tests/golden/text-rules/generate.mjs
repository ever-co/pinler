// SPDX-License-Identifier: Apache-2.0
// Words, keys, slugs, names found in a text, quoted passages, lengths, and what counts as an address.
import { createHash } from 'node:crypto';

const texts = [
  '', ' ', 'How to cut no-shows at a salon', 'How to cut no shows at a salon!', 'Best salon apps 2026', 'Best salon apps of 1999 and 2100',
  'Best salon apps in 12026', 'Crème brûlée & café', 'Crème brûlée', 'Straße ÜBER Öl', 'ﬁnance ½ price ①', 'Ｆｕｌｌ　ｗｉｄｔｈ',
  '東京の美容室 ベスト10', 'ИТ для салонов', 'İstanbul ISPARTA ı', 'Ελλάδα ΣΟΦΟΣ', 'C++ vs. C# — which?', "Marie's salon", 'Marie’s salon',
  'acme.com review', 'Acme.com: a review', 'said ai', 'AI said', 'under_score and-dash', '  many   spaces\tand\nlines ', '---', '--a--',
  'a'.repeat(120), 'word '.repeat(30), 'x'.repeat(99) + ' y', '😀 smile 😀', '👩‍👩‍👧 family', 'हिन्दी शब्द', 'مرحبا بالعالم', '10% off', '₹500',
  'a b', 'a​b', 'a﻿b', 'a\u0085b', 'a᠎b', 'ǅ titlecase', 'ﬀ', 'ẞ', 'Å', 'K', '²', '१२ ٣', 'Ⅷ',
];
const terms = ['ai', 'AI', 'acme.com', 'Acme', 'salon', 'no-shows', 'no shows', '', '!!!', 'Straße', 'STRASSE', 'crème', 'creme', "Marie's",
  'Marie', 'c++', 'c', '東京', 'best salon', 'apps 2026', '😀'];
const bodies = [
  'You wrote "we tested every app with a small team" and we agree.', 'You wrote “we tested every app with a small team”.',
  'You wrote „wir haben jede App getestet“ dort.', 'Vous écrivez « nous avons testé chaque application » ici.',
  '«nous avons testé chaque application»', "It says 'we tested every app with a team' here.", 'It says ‘we tested every app with a team’ here.',
  'It says ‘the salon’s best app is this one’ here.', '"too short"', '"three words only"', '"four words are enough"',
  'a 5" screen and a 6" screen are both fine here', 'say"we tested every app with a team"now', '" spaces inside the quote marks "',
  'two "quotes that have four words" and "another that has four words"', '"a quote\nover two whole lines"',
  '“nested ‘quotes of four words’ inside this”', '""', '“”', 'no quotes at all', '"unclosed quote with many words', '"!!! ??? ... ---"',
];
// The edges: seven and eight characters, a word directly beside a mark, and signs only one language takes for a space.
bodies.push('“a b c d”', '“a b c de”', '"a b c d"', '"a b c de"', '‘a b c d’', '‘a b c de’', '„a b c d“', '„a b c de“', '«a b c d»', '«a b c de»',
  'say "we tested every app with a team"now', 'say"we tested every app with a team" now', 'say ‘we tested every app with a team’now',
  'say‘we tested every app with a team’ now', '2"we tested every app with a team" now', '"\u0085we tested every app\u0085"', '"\ufeffwe tested every app"',
  '“\u0085we tested every app\ufeff”', '‘the salon’s app’s best side’', '“ab cd ef”', '“we tested every app“ with a small team”', '„we tested every app”',
  '"we tested every app" "with a small team"', '"we tested every app""with a small team"', '‘we tested every app’ ‘with a small team’');
const linkTexts = [
  'See https://slotwise.example.com/.', 'See https://slotwise.example.com/a?b=1&c=2, and http://a.example!', '(https://a.example/path)',
  '[site](https://a.example/b)', 'https://a.example/x_(y)', '<https://a.example>', 'HTTPS://A.EXAMPLE/Path', 'ftp://a.example',
  'xhttps://a.example', 'éhttps://a.example', 'https://a.example/é?q=ü', 'https://a.example...', 'https://', '"https://a.example/"',
  'https://a.example/a\nhttps://b.example/b', 'www.a.example', 'https://user:pass@a.example/;', 'https://a.example/a’s',
  'https://a.example/a\u0085b', 'https://a.example/a\ufeffb', 'https://a.example/a\u00a0b', 'http://http://a.example', 'httpshttps://a.example',
  '_https://a.example', '-https://a.example', 'https://,', 'https://a.example?!', 'HTTP://a.example', 'https:/a.example', '東https://a.example',
];
const emails = [
  'a@b.co', 'editor@reviews.example.org', 'EDITOR@Example.ORG', 'first.last+tag@example.co.uk', 'a@localhost', 'a@b', '@example.com', 'a@',
  'a b@example.com', '"a b"@example.com', 'a@example..com', '.a@example.com', 'a.@example.com', 'a..b@example.com', 'a@-example.com',
  'a@example-.com', 'a@exam_ple.com', 'a@example.c', 'a@example.123', 'a@[127.0.0.1]', 'a@127.0.0.1', 'é@example.com', 'a@exämple.com',
  'a@xn--exmple-cua.com', 'Editor <a@example.com>', 'a@example.com ', ' a@example.com', 'a@example.com\n', 'a@example.com,b@example.com',
  "o'neil@example.com", 'a!#$%&*/=?^_`{|}~b@example.com', 'a'.repeat(64) + '@example.com', 'a'.repeat(65) + '@example.com',
  'a@' + 'b'.repeat(63) + '.com', 'a@' + 'b'.repeat(64) + '.com', 'a@' + 'bcd.'.repeat(62) + 'com', 'a@' + 'bcd.'.repeat(63) + 'com',
  'a@example.com.', 'a@@example.com', 'logo@2x.png', 'no-reply@example.com', 'noreply@example.com', 'a@example.photography', '1@2.com',
  'a@b.c.d.example', '%@example.com', 'a%b@example.com', 'a@example.com?subject=x', 'mailto:a@example.com', '😀@example.com', 'a@😀.com',
  'a@example.com​', 'a b@example.com', '',
];
// 254 characters are the most for the whole address, 64 bytes for the mailbox.
const domainOf = (length) => 'b'.repeat(50) + '.' + 'c'.repeat(50) + '.' + 'd'.repeat(50) + '.' + 'e'.repeat(length - 157) + '.com';
emails.push('a'.repeat(54) + '@' + domainOf(199), 'a'.repeat(55) + '@' + domainOf(199), 'é'.repeat(32) + '@example.com', 'é'.repeat(33) + '@example.com',
  '"', '"@example.com', '""@example.com', '"a"@example.com', '"a\\"b"@example.com', '"a"b"@example.com', '"a\\"@example.com', '"a\nb"@example.com',
  '"a\\\nb"@example.com', '"é😀"@example.com', '"é"@example.com', 'a\u00a0b@example.com', '"a\u00a0b"@example.com', 'a\u0085@example.com',
  '"a@b"@example.com', 'a@b@example.com', 'a\u0000@example.com', '\ue000@example.com', '"\u0000"@example.com');
const addresses = [
  'https://example.com', 'http://example.com', 'HTTPS://EXAMPLE.COM/A', 'example.com', '//example.com', 'ftp://example.com', 'https://localhost',
  'http://localhost:3000/x', 'https://127.0.0.1', 'https://127.0.0.1:8080/a', 'https://[::1]/', 'https://[2001:db8::1]:443/', 'https://[::1',
  'https://example.com:443/', 'https://example.com:0/', 'https://example.com:65535/', 'https://example.com:65536/', 'https://example.com:/',
  'https://example.com:80a/', 'https://user@example.com/', 'https://user:pass@example.com/', 'https://user:a:b@example.com/', 'https://@example.com/',
  'https://example', 'https://example.', 'https://example.com./', 'https://exa_mple.com/', 'https://-example.com', 'https://example-.com',
  'https://exämple.com/ü', 'https://xn--exmple-cua.com', 'https://example.com/a b', 'https://example.com/a%20b', 'https://example.com/?q=<b>',
  'https://example.com/<b>', 'https://example.com/#a#b', 'https://example.com/?a?b', 'https://example.com?a=1', 'https://example.com#a',
  'https://example.com/"x"', "https://example.com/'x'", 'https://example.com/a\\b', 'https:/example.com', 'https:example.com', 'https://',
  'javascript:alert(1)', 'mailto:a@example.com', 'data:text/html,x', ' https://example.com', 'https://example.com ', 'https://example.com\n',
  'https://' + 'a.'.repeat(120) + 'com/', 'https://example.com/' + 'a'.repeat(2060), 'https://example.com/' + 'a'.repeat(2064), 'https://example.com/' + 'a'.repeat(2065),
  'https://example.com/' + '😀'.repeat(1032), 'https://example.com/' + '😀'.repeat(1033),
  'https://example.c/', 'https://example.123/', 'https://1.2.3/', 'https://a.b.c.d.example.photography/', 'https://example.com//a//b',
  'https://example.com/😀', 'https://😀.com/', 'https://example.com/{a}', 'https://example.com/[a]', 'https://exam ple.com/',
  'https://example.com/a\u0085b', 'https://example.com/a\ufeffb', 'https://[::1]:/', 'https://[::1]:0/', 'https://[::1]x/', 'https://[::1%25eth0]/',
  'https://[::1%eth0]/', 'https://[::1%]/', 'https://[1.2.3.4]/', 'https://[::ffff:1.2.3.4]/', 'https://[1:2:3:4:5:6:7::]/', 'https://[1:2:3:4:5:6:7:8:9]/',
  'https://01.2.3.4/', 'https://1.2.3.256/', 'https://example.com:0080/', 'https://example.com:99999999999999999999/', 'https://:80/', 'https://:@example.com/',
  'https://:pass@example.com/', 'https:user@example.com', 'https:us%65r@example.com', 'https:us er@example.com', 'https:80', 'https:a!b@example.com/',
  'https:///example.com', 'https:////example.com', 'https://example.com:80:80/', 'https://example.com/a@b:c', 'HTTP:example.com', 'ht-tp://example.com',
  'https://%65xample.com/', 'https://example.com/a?next=https://b.example/', 'https://a@b@example.com/', '',
];
const domains = [
  'example.com', 'www.example.com', 'WWW.Example.COM', 'example.com.', 'example.com..', 'localhost', 'example', '', ' ', 'example .com',
  '127.0.0.1', '1.2.3.4', '[::1]', 'exa_mple.com', '-example.com', 'example-.com', 'ex--ample.com', 'xn--exmple-cua.com', 'example.xn--p1ai',
  'example.xn-', 'example.x', 'exämple.com', 'EXÄMPLE.com', '例え.jp', '例え.テスト', 'straße.de', 'example.c0m', 'example.1com', 'example.com:8080',
  'user@example.com', 'ex%61mple.com', 'example。com', '😀.com', 'example.😀😀', 'ｅxample.com', 'a　b.com', 'a.b　c', 'example.©©', 'https://example.com',
  'a'.repeat(63) + '.com', 'a'.repeat(64) + '.com', 'a.' + 'b'.repeat(63), 'a.' + 'b'.repeat(64), 'a.'.repeat(200) + 'co',
];
const lengths = ['', 'abc', '😀😀😀', 'é', 'é', '👩‍👩‍👧', '❤️', '❤︎', '🇫🇷', '日本語', '️', 'a️️', '😀️',
  '1️⃣', ' ', '\n', 'ﬁ'];
const figures = ['40% of salons', '2040 salons', '140 salons', '40.5 salons', '1,40 salons', '40,000 salons', 'about 40.', '40', '$40', 'v40b',
  '40 40.1', '3.5 hours', '305 hours', '13.5 hours', ''];
const listings = ['acme/pg and more', 'acme/pg-bridge', 'see acme/pg.', 'acme/pg.js', 'xacme/pg', '(acme/pg)', 'acme/pg_2', 'github.com/acme/pg'];
const roles = ['press@a.example', 'Press+x@a.example', 'dana@a.example', 'editor.in.chief@a.example', 'PR@a.example'];
const alphabet = ['a', 'b', 'salon', 'App', 'É', 'ß', 'İ', '東', '😀', '2026', '1999', '7', ' ', ' ', ' ', '-', '--', '_', '.', ',', '!', '&', '’',
  "'", '"', '“', '”', '\n', '\t', ' ', '́', 'ﬁ', '½'];

// Every character there is, in blocks, so the tables of two languages are compared and not a sample of them. A newer table
// knows more characters, so the input names the ones this table knows.
const blockSize = 0x1000;
const blocks = Array.from({ length: 0x110000 / blockSize }, (_, index) => index * blockSize);

function rangesOf(characters, pattern) {
  const ranges = [];
  for (const character of characters.filter((one) => pattern.test(one))) {
    const code = character.codePointAt(0);
    const last = ranges.at(-1);
    if (last?.[1] === code - 1) last[1] = code;
    else ranges.push([code, code]);
  }
  return ranges;
}

// Each character stands between two spaces, so it neither joins its neighbour nor changes its form.
const hashOf = (characters, change) =>
  createHash('sha256').update(characters.map((character) => ' ' + change(character) + ' ').join('')).digest('hex').slice(0, 16);

function charactersFrom(start) {
  const codes = Array.from({ length: blockSize }, (_, index) => start + index).filter((code) => code < 0xd800 || code > 0xdfff);
  return codes.map((code) => String.fromCodePoint(code));
}

function describe(ranges) {
  const codes = ranges.flatMap(([first, last]) => Array.from({ length: last - first + 1 }, (_, index) => first + index));
  const characters = codes.map((code) => String.fromCodePoint(code));
  return {
    letters: rangesOf(characters, /\p{L}/u), numbers: rangesOf(characters, /\p{N}/u), spaces: rangesOf(characters, /\s/u),
    lower: hashOf(characters, (character) => character.toLowerCase()),
    nfkc: hashOf(characters, (character) => character.normalize('NFKC')),
    nfkd: hashOf(characters, (character) => character.normalize('NFKD')),
  };
}

const each = (list) => list.map((value) => [value]);

export default async function generate({ old, oldPackage, cases, file, seeded }) {
  const rules = await old('apps/api/dist/content-rules.js');
  const pitches = await old('apps/api/dist/pitches.js', ['saysNumber']);
  const contacts = await old('packages/providers/dist/contact-points.js', ['usableAddress']);
  const { slugify } = await old('packages/destinations/dist/render.js');
  const { normalizeHeading } = await old('packages/destinations/dist/markdown.js');
  const { mentioned } = await old('apps/api/dist/listing-reader.js', ['mentioned']);
  const validator = oldPackage('apps/api', 'class-validator');
  const random = seeded(41);
  const randomText = () => Array.from({ length: 1 + random.below(14) }, () => random.pick(alphabet)).join('');
  const made = [...new Set(Array.from({ length: 150 }, randomText))];
  const all = each([...texts, ...made]);

  const content = ['apps/api/src/content-rules.ts'];
  const known = blocks.map((start) => [rangesOf(charactersFrom(start), /\P{Cn}/u)]).filter(([ranges]) => ranges.length);
  await cases('characters', content, describe, known);
  await cases('words', content, rules.words, all);
  await cases('text-key', content, rules.textKey, all);
  await cases('slug', content, rules.slugFor, all);
  await cases('mentions', content, rules.mentions, [...texts, ...made.slice(0, 20)].flatMap((text) => terms.map((term) => [text, term])));
  await cases('first-mention', content, rules.firstMention, texts.map((text) => [text, terms]));
  await cases('destination-slug', ['packages/destinations/src/render.ts'], slugify, all);
  await cases('heading', ['packages/destinations/src/markdown.ts'], normalizeHeading,
    [...all, ...each(['[Apps](https://a.example) & tools', '**Bold** [a](b) [c](d)', '[open('])]);
  await cases('listing-mention', ['apps/api/src/listing-reader.ts'], mentioned,
    [...listings.map((text) => [text, 'Acme/PG']), ['a+b', 'a+b'], ['aab', 'a+b']]);

  const pitch = ['apps/api/src/pitches.ts'];
  await cases('quoted-passages', pitch, pitches.quotedPassages, each([...bodies, ...made.slice(0, 60)]));
  await cases('links-in-text', pitch, pitches.linksInText, each(linkTexts));
  await cases('says-number', pitch, pitches.saysNumber, figures.flatMap((text) => [[text, '40'], [text, '3.5']]));

  // A request is checked by the validation library of the old server, the text of a page by a pattern of our own.
  const request = ['apps/api/src/dto.ts'];
  const page = ['packages/providers/src/contact-points.ts'];
  await cases('email-in-request', request, (text) => validator.isEmail(text, {}), each(emails));
  await cases('email-on-page', page, contacts.usableAddress, each(emails));
  await cases('email-of-role', page, contacts.isRoleAddress, each(roles));
  await cases('domain-in-request', request, (text) => validator.isFQDN(text), each(domains));
  await cases('web-address-in-request', request, (text, protocols) => validator.isURL(text, { protocols, require_protocol: true }),
    [['https', 'http'], ['https']].flatMap((protocols) => addresses.map((text) => [text, protocols])));

  // A request counts characters: a pair of surrogates is one and a variation selector none. Other code counts UTF-16 units.
  const inRequest = (text) => Array.from({ length: text.length + 1 }, (_, most) => most).find((most) => validator.length(text, 0, most));
  await cases('length', request, (text) => ({ inRequest: inRequest(text), units: text.length }), each(lengths));

  const { pitchLimits, mailtoMaxLength, longPitchWords } = pitches;
  const limits = {
    pitch: { ...pitchLimits, mailto: mailtoMaxLength, longWords: longPitchWords },
    outreach: (await old('apps/api/dist/outreach.js')).outreachLimits,
    prospects: (await old('apps/api/dist/prospects.js')).prospectLimits,
    buyerQuestions: (await old('apps/api/dist/buyer-questions.js')).buyerQuestionLimits,
    pressRelease: (await old('apps/api/dist/press-releases.js')).pressReleaseLimits,
    content: { headline: rules.headlineMaxLength, brief: rules.briefMaxLength, slug: rules.slugMaxLength, openHeadlines: rules.openHeadlineLimit },
  };
  file('limits.json', JSON.stringify(limits, null, 1) + '\n');
}
