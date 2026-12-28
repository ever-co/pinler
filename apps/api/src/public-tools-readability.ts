// Readability report for English text: Flesch-Kincaid grade, Flesch reading ease and concrete tips.
// Markdown, HTML tags, URLs and e-mail addresses are removed before counting.
// Kept in step with the website copy (app/tools/lib/readability.mjs in ever-pinler-website): same rules, same messages.

export type LongSentence = { text: string; words: number };
export type ReadabilityBand = 'very easy' | 'easy' | 'fairly easy' | 'plain' | 'fairly hard' | 'hard' | 'very hard';
export type ReadabilityReport = {
  words: number;
  sentences: number;
  syllables: number;
  characters: number;
  paragraphs: number;
  fleschKincaidGrade: number;
  fleschReadingEase: number;
  averageSentenceLength: number;
  averageSyllablesPerWord: number;
  longSentences: LongSentence[];
  longSentenceCount: number;
  complexWords: number;
  passiveHints: number;
  readingMinutes: number;
  band: ReadabilityBand | null;
  tips: string[];
};

type Sentence = { text: string; words: string[] };
type LineKind = 'heading' | 'list' | 'table' | 'text';
type ParagraphState = { paragraphs: string[][]; segments: string[]; lines: string[]; standalone: boolean };
type EntityReplacer = (entity: string, name: string) => string;
type MarkupStep = (text: string) => string;
type RawTextName = 'script' | 'style';
type ReportCounts = { sentences: Sentence[]; words: string[]; paragraphCount: number };

const WORDS_PER_MINUTE = 238;
const LONG_SENTENCE_WORDS = 25;
const LONG_SENTENCE_LIMIT = 10;
const TARGET_GRADE = 8;
const COLLEGE_GRADE = 13;
const LONG_AVERAGE_SENTENCE = 20;
const COMPLEX_WORD_SHARE = 0.15;
const PASSIVE_SHARE = 0.1;
const LONG_PARAGRAPH_WORDS = 150;

const WORD_PATTERN = /(?:\p{L}\.){2,}|[\p{L}\p{N}]+(?:(?:['’-]|[.,](?=\p{N}))[\p{L}\p{N}]+)*/gu;
const BOUNDARY_PATTERN = /[.!?]+["'”’)\]]*(?=\s|$)/g;
const PASSIVE_PATTERN = /\b(?:was|were|is|are|been|being|be)\s+([a-z]+ed)\b/gi;
const NOT_PARTICIPLES = new Set(['red', 'bed', 'shed', 'hundred', 'sacred', 'naked', 'wicked', 'rugged', 'kindred']);

// Never the end of a sentence: titles and Latin shorthand.
const MID_SENTENCE_ABBREVIATIONS = new Set([
  'mr', 'mrs', 'ms', 'dr', 'prof', 'sr', 'jr', 'st', 'mt', 'rev', 'gen', 'col', 'capt', 'lt', 'sgt',
  'vs', 'cf', 'eg', 'ie', 'e.g', 'i.e', 'viz', 'approx', 'dept', 'al', 'ca'
]);
// Not the end of a sentence when a number follows, as in "No. 5".
const NUMBER_ABBREVIATIONS = new Set(['no', 'nos', 'vol', 'fig', 'figs', 'pp', 'ch', 'sec', 'art']);
// The end of a sentence only when the next word starts with a capital letter.
const FLEXIBLE_ABBREVIATIONS = new Set([
  'etc', 'inc', 'ltd', 'co', 'corp', 'jan', 'feb', 'mar', 'apr', 'jun', 'jul', 'aug', 'sep', 'sept',
  'oct', 'nov', 'dec', 'a.m', 'p.m', 'u.s', 'u.k', 'ph.d'
]);

const NAMED_ENTITIES: Readonly<Record<string, string>> = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ' };

// Each step runs in time linear in the text: no pattern can rescan the rest of the text from every
// position, since one request must not hold the API's thread.
const MARKUP_STEPS: readonly MarkupStep[] = [
  replaceAll(/```[\s\S]*?```/g, '\n\n'),
  replaceAll(/~~~[\s\S]*?~~~/g, '\n\n'),
  dropRawTextElements,
  dropComments,
  replaceAll(/<br\s*\/?>/gi, '\n'),
  replaceAll(
    /<\/?(?:p|div|section|article|header|footer|aside|nav|main|li|ul|ol|h[1-6]|blockquote|pre|table|thead|tbody|tr|td|th|dl|dt|dd|figure|figcaption|hr)\b[^<>]*>/gi,
    '\n\n'
  ),
  replaceAll(/<\/?[a-z][^<>]*>/gi, ''),
  replaceAll(/&(#x[0-9a-f]+|#\d+|[a-z]+);/gi, decodeEntity),
  replaceAll(/!\[[^\][]*\]\((?:[^()]|\([^()]*\))*\)/g, ' '),
  replaceAll(/\[([^\][]+)\]\((?:[^()]|\([^()]*\))*\)/g, '$1'),
  replaceAll(/\[([^\][]+)\]\[[^\][]*\]/g, '$1'),
  replaceAll(/^[ \t]*\[[^\]\n]+\]:\s*\S+.*$/gm, ''),
  replaceAll(/\b(?:https?:\/\/|www\.)\S+/gi, ' '),
  replaceAll(/\S+/g, hideEmail)
];

const RAW_TEXT_OPENING = /<(script|style)\b/gi;
const RAW_TEXT_CLOSING: Record<RawTextName, RegExp> = { script: /<\/script\s*>/gi, style: /<\/style\s*>/gi };

const QUOTE_MARKER = /^\s*(?:>\s?)+/;
const RULE_LINE = /^\s*(?:[-*_=]\s*){3,}$/;
const TABLE_DIVIDER = /^\s*(?:\|\s*)?:?-{3,}:?\s*(?:\|\s*:?-{3,}:?\s*)*(?:\|\s*)?$/;
const HEADING_MARKER = /^\s{0,3}#{1,6}\s+/;
const LIST_MARKER = /^\s*(?:[-*+]|\d+[.)])\s+/;
const STANDALONE_KINDS = new Set<LineKind>(['heading', 'table']);

/**
 * Measures how easy a text (plain text, Markdown or HTML) is to read.
 * averageSyllablesPerWord is rounded to two decimals, the other ratios to one.
 * characters counts letters and digits inside words.
 */
export function analyzeReadability(text: string): ReadabilityReport {
  const source = String(text ?? '').replace(/^﻿/, '');
  const plainText = stripMarkup(source.replace(/\r\n?/g, '\n'));
  const paragraphs = splitIntoParagraphs(plainText).map(paragraphSentences);
  const nonEmptyParagraphs = paragraphs.filter((sentences) => sentences.length > 0);
  const sentences = nonEmptyParagraphs.flat();
  const words = sentences.flatMap((sentence) => sentence.words);
  if (words.length === 0) return emptyReport();
  return buildReport({ sentences, words, paragraphCount: nonEmptyParagraphs.length });
}

function emptyReport(): ReadabilityReport {
  return {
    words: 0,
    sentences: 0,
    syllables: 0,
    characters: 0,
    paragraphs: 0,
    fleschKincaidGrade: 0,
    fleschReadingEase: 0,
    averageSentenceLength: 0,
    averageSyllablesPerWord: 0,
    longSentences: [],
    longSentenceCount: 0,
    complexWords: 0,
    passiveHints: 0,
    readingMinutes: 0,
    band: null,
    tips: []
  };
}

function buildReport({ sentences, words, paragraphCount }: ReportCounts): ReadabilityReport {
  const syllables = sum(words.map(countSyllables));
  const wordsPerSentence = words.length / sentences.length;
  const syllablesPerWord = syllables / words.length;
  const grade = 0.39 * wordsPerSentence + 11.8 * syllablesPerWord - 15.59;
  const ease = 206.835 - 1.015 * wordsPerSentence - 84.6 * syllablesPerWord;
  const longSentences = sentences.filter((sentence) => sentence.words.length > LONG_SENTENCE_WORDS);
  const passivePhrases = sentences.flatMap((sentence) => findPassivePhrases(sentence.text));
  const report: ReadabilityReport = {
    words: words.length,
    sentences: sentences.length,
    syllables,
    characters: sum(words.map(countLettersAndDigits)),
    paragraphs: paragraphCount,
    fleschKincaidGrade: roundTo(grade, 1),
    fleschReadingEase: roundTo(ease, 1),
    averageSentenceLength: roundTo(wordsPerSentence, 1),
    averageSyllablesPerWord: roundTo(syllablesPerWord, 2),
    longSentences: longSentences.slice(0, LONG_SENTENCE_LIMIT).map(describeLongSentence),
    longSentenceCount: longSentences.length,
    complexWords: words.filter(isComplexWord).length,
    passiveHints: passivePhrases.length,
    readingMinutes: Math.ceil(words.length / WORDS_PER_MINUTE),
    band: bandFor(ease),
    tips: []
  };
  report.tips = buildTips(report, passivePhrases);
  return report;
}

function describeLongSentence(sentence: Sentence): LongSentence {
  return { text: sentence.text, words: sentence.words.length };
}

function sum(numbers: number[]): number {
  let total = 0;
  for (const number of numbers) total += number;
  return total;
}

function roundTo(value: number, decimals: number): number {
  const factor = 10 ** decimals;
  const rounded = Math.round(value * factor) / factor;
  // Avoids returning -0, which prints as 0 but fails strict equality checks.
  if (rounded === 0) return 0;
  return rounded;
}

function countLettersAndDigits(word: string): number {
  const matches = word.match(/[\p{L}\p{N}]/gu) ?? [];
  return matches.length;
}

function bandFor(ease: number): ReadabilityBand {
  if (ease >= 90) return 'very easy';
  if (ease >= 80) return 'easy';
  if (ease >= 70) return 'fairly easy';
  if (ease >= 60) return 'plain';
  if (ease >= 50) return 'fairly hard';
  if (ease >= 30) return 'hard';
  return 'very hard';
}

function stripMarkup(text: string): string {
  let clean = text;
  for (const step of MARKUP_STEPS) clean = step(clean);
  return clean;
}

function replaceAll(pattern: RegExp, replacement: string | EntityReplacer): MarkupStep {
  return (text) => applyReplacement(text, pattern, replacement);
}

// script and style elements go with their content. One that is never closed stays as it is, and so
// does every later one of the same name, since no closing tag follows it either.
function dropRawTextElements(text: string): string {
  const parts: string[] = [];
  const unclosed = new Set<RawTextName>();
  let position = 0;
  for (const opening of text.matchAll(RAW_TEXT_OPENING)) {
    const name = opening[1]!.toLowerCase() as RawTextName;
    const isInsideDropped = opening.index < position;
    if (isInsideDropped || unclosed.has(name)) continue;
    const closingEnd = findClosingEnd(text, name, opening.index + opening[0].length);
    if (closingEnd === -1) {
      unclosed.add(name);
      continue;
    }
    parts.push(text.slice(position, opening.index), '\n\n');
    position = closingEnd;
  }
  parts.push(text.slice(position));
  return parts.join('');
}

function findClosingEnd(text: string, name: RawTextName, from: number): number {
  const closing = RAW_TEXT_CLOSING[name];
  closing.lastIndex = from;
  const match = closing.exec(text);
  if (match === null) return -1;
  return match.index + match[0].length;
}

function dropComments(text: string): string {
  const parts: string[] = [];
  let position = 0;
  let start = text.indexOf('<!--');
  while (start !== -1) {
    const end = text.indexOf('-->', start + 4);
    if (end === -1) break;
    parts.push(text.slice(position, start), ' ');
    position = end + 3;
    start = text.indexOf('<!--', position);
  }
  parts.push(text.slice(position));
  return parts.join('');
}

// Like name@example.com: an @ after the first character, then a dot with characters on both sides.
function hideEmail(token: string): string {
  const at = token.indexOf('@', 1);
  if (at === -1) return token;
  const dot = token.indexOf('.', at + 2);
  const hasDomain = dot !== -1 && dot < token.length - 1;
  if (hasDomain) return ' ';
  return token;
}

function applyReplacement(text: string, pattern: RegExp, replacement: string | EntityReplacer): string {
  if (typeof replacement === 'string') return text.replace(pattern, replacement);
  return text.replace(pattern, replacement);
}

function decodeEntity(entity: string, name: string): string {
  const lowerName = name.toLowerCase();
  if (lowerName.startsWith('#x')) return codePointText(Number.parseInt(lowerName.slice(2), 16), entity);
  if (lowerName.startsWith('#')) return codePointText(Number.parseInt(lowerName.slice(1), 10), entity);
  return NAMED_ENTITIES[lowerName] ?? entity;
}

function codePointText(codePoint: number, fallback: string): string {
  const isWholeNumber = Number.isInteger(codePoint);
  const isInRange = codePoint > 0 && codePoint <= 0x10ffff;
  if (!isWholeNumber || !isInRange) return fallback;
  return String.fromCodePoint(codePoint);
}

// A paragraph is a block between blank lines. Inside it, headings, list items and table rows
// are separate segments, so a heading without a full stop never merges with the next sentence.
function splitIntoParagraphs(text: string): string[][] {
  const state: ParagraphState = { paragraphs: [], segments: [], lines: [], standalone: false };
  for (const rawLine of text.split('\n')) addLine(state, rawLine);
  closeParagraph(state);
  return state.paragraphs;
}

function addLine(state: ParagraphState, rawLine: string): void {
  const line = rawLine.replace(QUOTE_MARKER, '');
  const isBreak = line.trim() === '' || RULE_LINE.test(line);
  if (isBreak) {
    closeParagraph(state);
    return;
  }
  if (TABLE_DIVIDER.test(line)) return;
  const kind = lineKind(line);
  const startsSegment = kind !== 'text' || state.standalone;
  if (startsSegment) closeSegment(state);
  state.lines.push(stripLineMarker(line, kind));
  state.standalone = STANDALONE_KINDS.has(kind);
}

function lineKind(line: string): LineKind {
  if (HEADING_MARKER.test(line)) return 'heading';
  if (LIST_MARKER.test(line)) return 'list';
  if (line.trim().startsWith('|')) return 'table';
  return 'text';
}

function stripLineMarker(line: string, kind: LineKind): string {
  if (kind === 'heading') return line.replace(HEADING_MARKER, '').replace(/\s#+\s*$/, '');
  if (kind === 'list') return line.replace(LIST_MARKER, '');
  return line;
}

function closeSegment(state: ParagraphState): void {
  if (state.lines.length > 0) state.segments.push(state.lines.join(' '));
  state.lines = [];
  state.standalone = false;
}

function closeParagraph(state: ParagraphState): void {
  closeSegment(state);
  if (state.segments.length > 0) state.paragraphs.push(state.segments);
  state.segments = [];
}

function paragraphSentences(segments: string[]): Sentence[] {
  return segments.flatMap(segmentSentences);
}

function segmentSentences(segment: string): Sentence[] {
  const text = segment.replace(/[*_`~|]+/g, ' ').replace(/\s+/g, ' ').trim();
  return splitSentences(text)
    .map((sentence) => ({ text: sentence, words: wordsOf(sentence) }))
    .filter((sentence) => sentence.words.length > 0);
}

function wordsOf(sentence: string): string[] {
  const matches = sentence.match(WORD_PATTERN) ?? [];
  return [...matches];
}

function splitSentences(text: string): string[] {
  const sentences: string[] = [];
  let start = 0;
  for (const match of text.matchAll(BOUNDARY_PATTERN)) {
    if (!endsSentence(text, match)) continue;
    const end = match.index + match[0].length;
    sentences.push(text.slice(start, end).trim());
    start = end;
  }
  sentences.push(text.slice(start).trim());
  return sentences.filter((sentence) => sentence !== '');
}

function endsSentence(text: string, match: RegExpExecArray): boolean {
  const punctuation = match[0];
  if (/[!?]/.test(punctuation)) return true;
  if (punctuation.startsWith('..')) return true;
  const word = wordBefore(text, match.index);
  const nextChar = firstCharAfter(text, match.index + punctuation.length);
  return !isAbbreviation(word, nextChar);
}

function wordBefore(text: string, index: number): string {
  let start = index;
  while (start > 0 && !isSpace(text[start - 1]!)) start -= 1;
  return text.slice(start, index).replace(/^[("'“‘[]+/, '').toLowerCase();
}

function firstCharAfter(text: string, index: number): string {
  let position = index;
  while (position < text.length && isSpace(text[position]!)) position += 1;
  return text.charAt(position);
}

function isSpace(char: string): boolean {
  return /\s/.test(char);
}

function isAbbreviation(word: string, nextChar: string): boolean {
  if (word === '') return false;
  if (/^\p{L}$/u.test(word)) return true;
  if (MID_SENTENCE_ABBREVIATIONS.has(word)) return true;
  if (FLEXIBLE_ABBREVIATIONS.has(word)) return !isUpperCaseLetter(nextChar);
  if (/^(?:\p{L}\.)+\p{L}$/u.test(word)) return true;
  if (NUMBER_ABBREVIATIONS.has(word)) return /^\p{N}$/u.test(nextChar);
  return false;
}

function isUpperCaseLetter(char: string): boolean {
  const hasCase = char.toUpperCase() !== char.toLowerCase();
  return hasCase && char === char.toUpperCase();
}

function findPassivePhrases(text: string): string[] {
  const phrases: string[] = [];
  for (const match of text.matchAll(PASSIVE_PATTERN)) {
    if (isParticiple(match[1])) phrases.push(match[0]);
  }
  return phrases;
}

function isParticiple(word: string): boolean {
  const lowerWord = word.toLowerCase();
  if (lowerWord.endsWith('eed')) return false;
  return !NOT_PARTICIPLES.has(lowerWord);
}

/** English syllable estimate: vowel groups, minus silent endings, plus common vowel pairs that split. */
export function countSyllables(word: string): number {
  let total = 0;
  for (const part of String(word).split('-')) total += countPartSyllables(part);
  return Math.max(1, total);
}

function countPartSyllables(part: string): number {
  const letters = toPlainLetters(part);
  if (letters === '') return 0;
  const stem = dropSilentEnding(letters).replace(/^y/, '');
  const vowelGroups = stem.match(/[aeiouy]+/g) ?? [];
  const splitPairs = countSplitVowelPairs(stem);
  const silentMiddleE = countSilentMiddleE(letters);
  return Math.max(1, vowelGroups.length + splitPairs - silentMiddleE);
}

function toPlainLetters(part: string): string {
  const withoutAccents = part.normalize('NFD').replace(/[̀-ͯ]/g, '');
  return withoutAccents.toLowerCase().replace(/[^a-z]/g, '');
}

function dropSilentEnding(word: string): string {
  if (word.length <= 2) return word;
  // A consonant before -le, -les or -led keeps the ending voiced: table, tables, settled.
  if (/[^aeiouy]l(?:e|es|ed)$/.test(word)) return word;
  if (word.endsWith('ed')) return dropEdEnding(word);
  if (word.endsWith('es')) return dropEsEnding(word);
  const hasSilentE = word.endsWith('e') && !word.endsWith('ee');
  if (hasSilentE) return word.slice(0, -1);
  return word;
}

// -ed is its own syllable only after t or d: wanted, needed, but jumped, played.
function dropEdEnding(word: string): string {
  if (/[td]ed$/.test(word)) return word;
  return word.slice(0, -2);
}

// -es is its own syllable after a vowel or a hissing sound: goes, boxes, places, pages.
function dropEsEnding(word: string): string {
  if (/[aeiouysxzcgh]es$/.test(word)) return word;
  return word.slice(0, -2);
}

function countSplitVowelPairs(stem: string): number {
  const ingAfterVowel = Number(/[aeiouy]ing$/.test(stem));
  const finalEa = Number(stem.length > 3 && stem.endsWith('ea'));
  const iBeforeVowel = (stem.match(/[bdfkmprvwz]i[aou]/g) ?? []).length;
  const uBeforeA = (stem.match(/[bcdfhjklmnprstvwxz]ua/g) ?? []).length;
  return ingAfterVowel + finalEa + iBeforeVowel + uBeforeA;
}

// A silent e before a suffix still forms its own vowel group: lovely, careful, statement.
function countSilentMiddleE(letters: string): number {
  const beforeSuffix = /[^aeiouy]e(?:ly|ful|fully|less|lessly|ness)$/.test(letters);
  const beforeMent = /[^aeiouyl]ements?$/.test(letters);
  return Number(beforeSuffix) + Number(beforeMent);
}

// Words that reach three syllables only through -es, -ed or -ing do not count as complex.
function isComplexWord(word: string): boolean {
  if (countSyllables(word) < 3) return false;
  const stem = word.toLowerCase().replace(/(?:es|ed|ing)$/, '');
  if (stem === word.toLowerCase()) return true;
  return countSyllables(stem) >= 3;
}

function buildTips(report: ReadabilityReport, passivePhrases: string[]): string[] {
  const tips: string[] = [];
  addLongSentenceTip(tips, report.longSentenceCount);
  addGradeTip(tips, report.fleschKincaidGrade);
  addSentenceLengthTip(tips, report.averageSentenceLength);
  addComplexWordTip(tips, report.complexWords, report.words);
  addPassiveTip(tips, passivePhrases, report.sentences);
  addParagraphTip(tips, report.words, report.paragraphs);
  return tips;
}

function addLongSentenceTip(tips: string[], count: number): void {
  if (count === 0) return;
  if (count === 1) {
    tips.push(`1 sentence has more than ${LONG_SENTENCE_WORDS} words. Split it.`);
    return;
  }
  tips.push(`${count} sentences have more than ${LONG_SENTENCE_WORDS} words. Split them.`);
}

function addGradeTip(tips: string[], grade: number): void {
  if (grade <= TARGET_GRADE + 1) return;
  tips.push(`Grade ${grade} is ${gradeLevel(grade)}. Aim for grade ${TARGET_GRADE} for a general audience.`);
}

function gradeLevel(grade: number): string {
  if (grade >= COLLEGE_GRADE) return 'college level';
  return 'high school level';
}

function addSentenceLengthTip(tips: string[], averageLength: number): void {
  if (averageLength <= LONG_AVERAGE_SENTENCE) return;
  tips.push(`Sentences average ${averageLength} words. Aim for 15 to 20.`);
}

function addComplexWordTip(tips: string[], complexWords: number, words: number): void {
  const share = complexWords / words;
  if (share <= COMPLEX_WORD_SHARE) return;
  const percent = Math.round(share * 100);
  tips.push(`${complexWords} words have three or more syllables (${percent}% of the text). Use shorter words where you can.`);
}

function addPassiveTip(tips: string[], passivePhrases: string[], sentences: number): void {
  const count = passivePhrases.length;
  if (count / sentences <= PASSIVE_SHARE) return;
  const example = passivePhrases[0].toLowerCase();
  if (count === 1) {
    tips.push(`1 phrase looks passive: "${example}". Use the active voice where you can.`);
    return;
  }
  tips.push(`${count} phrases look passive, like "${example}". Use the active voice where you can.`);
}

function addParagraphTip(tips: string[], words: number, paragraphs: number): void {
  const average = Math.round(words / paragraphs);
  if (average <= LONG_PARAGRAPH_WORDS) return;
  tips.push(`Paragraphs average ${average} words. Break them up so the page is easier to scan.`);
}
