// SPDX-License-Identifier: Apache-2.0
// The readability tool of the old API (`apps/api/src/public-tools-readability.ts`): the syllables of single words and
// the whole report on made-up texts, also texts picked because the old figures land at an edge of a band or a tip.
import { namedCases } from './common.mjs';

export const readabilityFile = 'apps/api/src/public-tools-readability.ts';
const readabilityBuilt = 'apps/api/dist/public-tools-readability.js';

const syllableWords = ['the', 'table', 'settled', 'makes', 'places', 'wanted', 'jumped', 'being', 'radio', 'usually', 'queue', 'area', 'idea',
  'create', 'creating', 'flying', 'seeing', 'lovely', 'careful', 'carefully', 'statement', 'agreement', 'elements', 'tables', 'able', 'needed',
  'played', 'boxes', 'pages', 'goes', 'yes', 'you', 'year', 'beautiful', 'naïve', 'café', 'résumé', 'co-operate', 'e-mail', '', '123', 'Straße',
  'ﬁnance', 'rhythm', 'fly', 'by', 'me', 'be', 'see', 'tree', 'agreed', 'freed', 'cooperate', 'studio', 'video', 'period', 'dual', 'actual',
  'situation', 'casual', 'quality', 'equal', 'language', 'persuade', 'tea', 'sea', 'plea', 'ocean', 'poem', 'lion', 'science', 'piano', 'y', 'yo',
  'ye', 'e', 'ed', 'es', 'le', 'les', 'led', 'bottle', 'bottled', 'bottles', 'smile', 'smiled', 'smiles', 'hope', 'hoped', 'hopes', 'loved',
  'ended', 'hated', 'cakes', 'eyes', 'sometimes', 'ourselves', 'hundred', 'sacred', 'anyway', 'everyone', 'something', 'MRI', 'OK', 'Zoë', 'über',
  'façade', 'naïveté', 'x-ray', 'well-being', 're-enter', '-', '--a', 'a-', 'TABLE', 'Wanted', 'improvement', 'management', 'settlement',
  'gracefully', 'homeless', 'likeness', 'safely', 'uselessly', 'Москва', 'ελληνικά', '東京', 'stayed', 'buyer', 'player', 'genuine', 'video-game',
  'readable', 'reusable', 'Y', 'yeast', 'yearly', 'yoyo', 'canoeing', 'eyeing', 'skiing', 'teeing', 'agreeing', 'sunny', 'bias', 'diet', 'fuel',
  'ruin', 'quiet', 'via', 'trial', 'mediaeval', 'aaa', 'zzz', 'ﬂy', 'ﬀ'];

const scripts = {
  cyrillic: 'Салон открыт с девяти утра. Запишитесь онлайн заранее!',
  greek: 'Το κομμωτήριο ανοίγει στις εννέα. Κλείστε ραντεβού online;',
  arabic: 'يفتح الصالون في التاسعة صباحا. احجز موعدك عبر الإنترنت؟',
  hebrew: 'המספרה נפתחת בתשע בבוקר. קבעו תור באינטרנט!',
  devanagari: 'सैलून सुबह नौ बजे खुलता है। ऑनलाइन बुकिंग करें।',
  han: '美容室は朝九時に開きます。オンラインで予約してください。',
  hangul: '미용실은 아침 아홉 시에 문을 엽니다. 온라인으로 예약하세요.',
  thai: 'ร้านเปิดเก้าโมงเช้า จองออนไลน์ได้เลย',
};

const texts = [
  ['an empty text', ''],
  ['only spaces', ' \t \n '],
  ['one word', 'Hello'],
  ['one word with a full stop', 'Hello.'],
  ['numbers only', '12 34. 5,000 and 3.5.'],
  ['a byte order mark at the start and in the middle', '﻿The cat sat.﻿The dog ran.'],
  ['line ends of every kind', 'One line\r\nTwo line\rThree line\n\nFour.'],
  ['headings, list items and table rows end a sentence', '# Big heading\nText under it\n## Second ##\n- first item\n- second item\n'
    + '1. one\n2) two\n+ plus item\n* star item\n| a | b |\n|---|:---:|\n| c | d |\nLast line.'],
  ['lines that are almost headings or list items', '#no space\n####### seven\n   # three spaces\n    # four spaces\n-item\n1.item\n*bold*'],
  ['quotes and rules split paragraphs', '> quoted line one.\n>> nested quote\n---\nAfter the rule.\n***\n___\n= = =\nEnd.'],
  ['code blocks are dropped, an unclosed one stays', 'Before.\n```\ncode here. More code.\n```\nMiddle.\n~~~\nmore code.\n~~~\nAfter.\n```\nopen code. Words.'],
  ['HTML blocks and inline tags', '<p>First <em>para</em>.</p><div>Second<br>line<br/>break</div><section>Third</section><span>inline</span> tail.'
    + '<h2>Head</h2><li>Item</li><table><tr><td>Cell</td></tr></table><hr>Done'],
  ['entities of every kind', 'A &amp; B &lt; C &gt; D &quot;E&quot; &apos;F&apos; G&nbsp;H &AMP; &copy; &#65;&#x42;&#X43; &#0; &#x110000; '
    + '&#xD83D;&#xDE00; &#55357;&#56832; &#xD83D; alone &#; &#x; &#12a; &unknown; done.'],
  ['comments, closed and open', 'Kept <!-- hidden. Words. --> one. <!---> Kept two. <!-- never closed. Still here.'],
  ['scripts and styles, closed, open and look-alikes', 'A.<script>hidden.</script>B.<STYLE>x</STYLE >C.<scripts>shown.</scripts>D.'
    + '<script>open. <script>again.</script>E.<style>open style'],
  ['links, pictures and references', 'See [the docs](https://a.example/docs) and [b(c)](https://a.example/x_(y)) and ![pic](p.png) and ![](q.png) '
    + 'and [ref text][r1] and [nested [x]](y).\n[r1]: https://a.example/ref "Title"\n  [r2]: <https://a.example/2>\nEnd.'],
  ['addresses of the web are dropped', 'Go to https://a.example/x or www.a.example or xhttps://b.example or (http://c.example/a.b).'],
  ['mail addresses are dropped', 'Write a@b.co or @team@example.com or a@b or a@b. or name@example.com. or a@.b.c or @x.y or ab@cd.e now.'],
  ['abbreviations inside a sentence', 'Mr. Smith, Mrs. Lee, Ms. Kim, Dr. Ray, Prof. Ito, Sr. Diaz, Jr. Bo, St. Paul, Mt. Fuji, Rev. Ash, Gen. Ott, Col. Pi, '
    + 'Capt. Oz, Lt. Ng, Sgt. Ma, vs. them, cf. That, eg. This, ie. That, e.g. Here, i.e. There, viz. These, approx. Ten, Dept. Of, al. Next, '
    + 'ca. Fifty met.'],
  ['abbreviations before a number', 'See No. 5 and No. five. Vol. 2 and Vol. Two. Fig. 3 and fig. A. Pp. 10 and Ch. 4 and Sec. 9 and Art. 1 and '
    + 'Nos. 7 and Figs. 8 end.'],
  ['abbreviations that may end a sentence', 'We sell etc. Prices vary. We sell etc. prices vary. Acme Inc. Then Ltd. then Co. Corp. Next. In Jan. '
    + 'Sales. At 5 p.m. Then 6 a.m. then. The U.S. Border and U.K. border. A Ph.D. Student and ph.d. student. Sept. Oct. Nov. Dec. Done.'],
  ['initials and single letters', 'J. K. Lee wrote it. A. Then B. then. Ж. Далее. É. Then.'],
  ['punctuation after the word before a full stop', '("Dr. Smith") came. [St. Paul] left. “Mr. Ray” sat.'],
  ['ends of sentences of every kind', 'Wait... then go. Really!? Yes?! No. "Quoted." (Inside.) [Box.] “Curly.” ’Single.’ End.Without space. Last'],
  ['decimals, groups of digits and versions', 'Rates of 3.5 percent and 1,000 people use version 1.2.3 today. It costs 3. Then 4.'],
  ['words with hyphens and apostrophes', "It's rock-n-roll, isn’t it? The well-known U.S.A. and e.g. co-op’s state-of-the-art work."],
  ['passive phrases', 'The work was finished early. The data were collected. The car is red. It is indeed true. It has been agreed. '
    + 'It is being sacred. They are wicked. It is needed. WAS FINISHED. It was  waited. It was\nended. It wasfinished. éwas finished. It was éclaired.'],
  ['one passive phrase in ten sentences gives no tip', 'The work was finished. ' + 'The cat sat. '.repeat(9)],
  ['one passive phrase in nine sentences gives a tip', 'The work was finished. ' + 'The cat sat. '.repeat(8)],
  ['two passive phrases in ten sentences', 'It was ended. It was mended. ' + 'The cat sat. '.repeat(8)],
  ['a long sentence of 25 words', 'cat '.repeat(25).trim() + '.'],
  ['a long sentence of 26 words', 'cat '.repeat(26).trim() + '.'],
  ['eleven long sentences show ten', ('cat '.repeat(26).trim() + '. ').repeat(11)],
  ['238 words read in one minute', 'cat '.repeat(238).trim() + '.'],
  ['239 words read in two minutes', 'cat '.repeat(239).trim() + '.'],
  ['a paragraph of 150 words', ('cat '.repeat(15).trim() + '. ').repeat(10)],
  ['a paragraph of 151 words', ('cat '.repeat(15).trim() + '. ').repeat(10) + 'cat.'],
  ['two paragraphs of 150.5 words on average', ('cat '.repeat(15).trim() + '. ').repeat(10) + 'cat.\n\n' + ('cat '.repeat(15).trim() + '. ').repeat(10)],
  ['three complex words in twenty', 'banana '.repeat(3) + 'cat '.repeat(17).trim() + '.'],
  ['four complex words in twenty', 'banana '.repeat(4) + 'cat '.repeat(16).trim() + '.'],
  ['complex words that reach three syllables only through an ending', 'Creating, boxes, wanted, decided, elevated, collected, opening, '
    + 'beautiful, wonderful, situation, envelopes.'],
  ['text in eight scripts', Object.values(scripts).join('\n\n')],
  ...Object.entries(scripts).map(([name, text]) => ['text in ' + name, text]),
  ['emoji and signs outside the basic plane', 'The 😀 cat sat. 𝐁𝐨𝐥𝐝 words here. ½ and ① count.'],
  ['spaces of every kind', 'One two three\u0085four　five​six. Seven. Eight.'],
  ['a very hard text', 'Comprehensive organizational transformation necessitates considerable institutional commitment.'],
  ['grade text of college level and long sentences', 'Notwithstanding considerable organizational complexity, institutional representatives '
    + 'collaboratively investigated international regulatory requirements, systematically evaluating alternative implementation methodologies '
    + 'and their potential consequences for stakeholders.'],
];

// Sentences of the word "cat" and of words of two and three syllables, so the figures can be set by counting.
function madeText(sentenceCount, words, twoSyllables, threeSyllables) {
  const pool = [...Array(threeSyllables).fill('banana'), ...Array(twoSyllables).fill('happy'),
    ...Array(words - twoSyllables - threeSyllables).fill('cat')];
  const sentences = Array.from({ length: sentenceCount }, () => []);
  for (const [index, word] of pool.entries()) sentences[index % sentenceCount].push(word);
  return sentences.map((list) => list.join(' ') + '.').join(' ');
}

// The same sums the old code makes, used only to choose input; the file holds what the old function answers.
function figures(sentenceCount, words, syllables) {
  const wordsPerSentence = words / sentenceCount;
  const syllablesPerWord = syllables / words;
  return {
    grade: 0.39 * wordsPerSentence + 11.8 * syllablesPerWord - 15.59,
    ease: 206.835 - 1.015 * wordsPerSentence - 84.6 * syllablesPerWord,
  };
}

function* shapes() {
  for (let sentenceCount = 1; sentenceCount <= 6; sentenceCount += 1) {
    for (let words = sentenceCount; words <= sentenceCount * 40; words += 1) {
      for (let threeSyllables = 0; threeSyllables <= Math.min(words, 12); threeSyllables += 1) {
        for (let twoSyllables = 0; twoSyllables + threeSyllables <= words; twoSyllables += 1) {
          const syllables = words + twoSyllables + 2 * threeSyllables;
          yield { sentenceCount, words, twoSyllables, threeSyllables, ...figures(sentenceCount, words, syllables) };
        }
      }
    }
  }
}

const roundsTo = (value, decimals) => Math.round(value * 10 ** decimals) / 10 ** decimals;

// Edges the old code decides by a figure before or after rounding, each found as the first made text that reaches it.
const edges = [
  ...[90, 80, 70, 60, 50, 30].flatMap((band) => [
    ['the ease rounds to ' + band + ' but its band is the one below', (shape) => shape.ease < band && roundsTo(shape.ease, 1) === band],
    ['the ease is just at ' + band, (shape) => shape.ease >= band && shape.ease < band + 0.05],
  ]),
  ['the grade rounds to 9, no tip', (shape) => shape.grade > 9 && roundsTo(shape.grade, 1) === 9],
  ['the grade rounds to 9.1, a tip of high school level', (shape) => roundsTo(shape.grade, 1) === 9.1],
  ['the grade rounds to 12.9', (shape) => roundsTo(shape.grade, 1) === 12.9],
  ['the grade rounds to 13 from below, college level', (shape) => shape.grade < 13 && roundsTo(shape.grade, 1) === 13],
  ['the grade is a little below zero and is written as zero', (shape) => shape.grade < 0 && shape.grade > -0.05],
  ['the ease is a little below zero and is written as zero', (shape) => shape.ease < 0 && shape.ease > -0.05],
  ['a negative grade halfway between two tenths', (shape) => shape.grade < 0 && Math.abs(shape.grade * 10 % 1) === 0.5],
  ['a negative ease halfway between two tenths', (shape) => shape.ease < 0 && Math.abs(shape.ease * 10 % 1) === 0.5],
  ['a grade halfway between two tenths', (shape) => shape.grade > 0 && shape.grade * 10 % 1 === 0.5],
  ['the ease is below zero', (shape) => shape.ease < -20],
];

function edgeTexts() {
  const found = [];
  const open = new Map(edges);
  for (const shape of shapes()) {
    for (const [name, matches] of open) {
      if (!matches(shape)) continue;
      found.push({ name, shape, text: madeText(shape.sentenceCount, shape.words, shape.twoSyllables, shape.threeSyllables) });
      open.delete(name);
    }
    if (open.size === 0) break;
  }
  return { found, missing: [...open.keys()] };
}

// The old function must count the made text the way the choice assumed, or the case proves another edge.
function checkCounts(analyzeReadability, { name, shape, text }) {
  const report = analyzeReadability(text);
  const syllables = shape.words + shape.twoSyllables + 2 * shape.threeSyllables;
  const same = report.words === shape.words && report.sentences === shape.sentenceCount && report.syllables === syllables;
  if (!same) throw new Error('The old code counts the text of "' + name + '" otherwise than the choice assumed.');
}

export default async function readability(tools, answers) {
  const { analyzeReadability, countSyllables } = await tools.old(readabilityBuilt);
  const from = [readabilityFile];
  let total = 0;
  total += await namedCases(tools, 'readability-syllables', from, countSyllables, syllableWords.map((word) => [JSON.stringify(word), [word]]), answers);
  total += await namedCases(tools, 'readability-texts', from, analyzeReadability, texts.map(([name, text]) => [name, [text]]), answers);
  const { found: edgesFound, missing } = edgeTexts();
  for (const edge of edgesFound) checkCounts(analyzeReadability, edge);
  const found = edgesFound.map(({ name, text }) => [name, text]);
  total += await namedCases(tools, 'readability-edges', from, analyzeReadability, found.map(([name, text]) => [name, [text]]), answers);
  return { total, missing };
}
