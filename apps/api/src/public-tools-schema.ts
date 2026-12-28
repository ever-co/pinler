// JSON-LD generators for articles, FAQ pages and Q&A pages, with checks based on schema.org
// and the published rich result requirements.
// Kept in step with the website copy (app/tools/lib/schema.mjs in ever-pinler-website): same rules, same messages.
// Every field is read defensively, so any object from a request is safe to pass in.

export type SchemaIssueSeverity = 'error' | 'warning';
export type SchemaIssue = { field: string; severity: SchemaIssueSeverity; message: string };
export type JsonLd = { [key: string]: JsonValue };
export type JsonValue = string | number | boolean | null | JsonValue[] | JsonLd;
export type SchemaResult = { json: JsonLd; text: string; issues: SchemaIssue[] };
export type StructuredDataKind = 'article' | 'faq' | 'qa';
export type StructuredDataResult = SchemaResult & { script: string };

export type AuthorInput = { name?: string; url?: string; type?: 'Person' | 'Organization' };
export type PersonInput = { name?: string; url?: string };
export type ArticleInput = {
  type?: 'Article' | 'BlogPosting' | 'NewsArticle';
  headline?: string;
  description?: string;
  url?: string;
  imageUrls?: string[];
  datePublished?: string;
  dateModified?: string;
  authors?: AuthorInput[];
  publisherName?: string;
  publisherLogoUrl?: string;
};
export type FaqInput = { items?: { question?: string; answer?: string }[] };
export type QaInput = {
  question?: { name?: string; text?: string; answerCount?: number | string; datePublished?: string; author?: PersonInput };
  answers?: {
    text?: string;
    upvoteCount?: number | string;
    datePublished?: string;
    url?: string;
    author?: PersonInput;
    accepted?: boolean;
  }[];
};

type UnknownRecord = Record<string, unknown>;
type JsonField = JsonValue | undefined;
type FilledEntry = { value: unknown; index: number };
type ParsedDate = { hasTime: boolean; hasZone: boolean; dateKey: string; timestamp: number };
type DateParts = { year: number; month: number; day: number; hour: number; minute: number; second: number };
type QaAnswers = { accepted: JsonLd[]; suggested: JsonLd[]; count: number };
type SchemaBuilder = (input: UnknownRecord) => SchemaResult;

const CONTEXT = 'https://schema.org';
const ARTICLE_TYPES = ['Article', 'BlogPosting', 'NewsArticle'];
const AUTHOR_TYPES = ['Person', 'Organization'];
const HEADLINE_LIMIT = 110;
const FAQ_ALLOWED_TAGS = new Set(['a', 'b', 'br', 'div', 'em', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'i', 'li', 'ol', 'p', 'strong', 'ul']);
const FAQ_ALLOWED_TAG_TEXT = 'a, b, br, div, em, h1-h6, i, li, ol, p, strong and ul';
const DATE_EXAMPLE = 'like 2026-03-14 or 2026-03-14T09:30:00+01:00';
const ISO_DATE =
  /^(\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2})(?::(\d{2})(?:\.\d+)?)?(Z|[+-]\d{2}(?::?\d{2})?)?)?$/;

const BUILDERS = new Map<string, SchemaBuilder>([
  ['article', (input) => articleSchema(input)],
  ['faq', (input) => faqSchema(input)],
  ['qa', (input) => qaSchema(input)]
]);

/** Builds one kind of markup from request input and adds the ready-to-paste script tag. */
export function structuredData(kind: StructuredDataKind, input: unknown): StructuredDataResult {
  const builder = BUILDERS.get(String(kind));
  if (builder === undefined) throw new Error('Choose a structured data kind: article, faq or qa.');
  if (!isRecord(input)) throw new Error('Send the structured data fields as a JSON object.');
  const result = builder(input);
  return { json: result.json, text: result.text, script: scriptTag(result.text), issues: result.issues };
}

/** Article, BlogPosting or NewsArticle markup. */
export function articleSchema(input: ArticleInput | UnknownRecord = {}): SchemaResult {
  const issues: SchemaIssue[] = [];
  const type = pickArticleType(input.type, issues);
  const headline = cleanText(input.headline);
  checkHeadline(headline, issues);
  const url = cleanText(input.url);
  checkUrl(issues, 'url', 'The page URL', url);
  const images = buildImages(input.imageUrls, issues);
  const datePublished = cleanText(input.datePublished);
  const dateModified = cleanText(input.dateModified);
  checkArticleDates(datePublished, dateModified, issues);
  const authors = buildArticleAuthors(input.authors, issues);
  const publisher = buildPublisher(input.publisherName, input.publisherLogoUrl, issues);
  const json = compact({
    '@context': CONTEXT,
    '@type': type,
    headline,
    description: cleanText(input.description),
    url,
    image: images,
    datePublished,
    dateModified,
    author: singleOrList(authors),
    publisher
  });
  return toResult(json, issues);
}

function pickArticleType(value: unknown, issues: SchemaIssue[]): string {
  const type = cleanText(value);
  if (type === '') return 'Article';
  if (ARTICLE_TYPES.includes(type)) return type;
  addIssue(issues, 'type', 'error', 'Type must be Article, BlogPosting or NewsArticle.');
  return 'Article';
}

function checkHeadline(headline: string, issues: SchemaIssue[]): void {
  if (headline === '') {
    addIssue(issues, 'headline', 'error', 'Add a headline. It is the title search engines show.');
    return;
  }
  const length = [...headline].length;
  if (length <= HEADLINE_LIMIT) return;
  const message = `The headline has ${length} characters. Keep it to ${HEADLINE_LIMIT} or fewer so it is not cut off.`;
  addIssue(issues, 'headline', 'warning', message);
}

function buildImages(imageUrls: unknown, issues: SchemaIssue[]): string[] {
  const images: string[] = [];
  for (const { value, index } of filledEntries(imageUrls)) {
    const url = cleanText(value);
    checkUrl(issues, `imageUrls[${index}]`, `Image ${index + 1}`, url);
    images.push(url);
  }
  if (images.length === 0) addIssue(issues, 'imageUrls', 'warning', 'Add at least one image; rich results need one.');
  return images;
}

function checkArticleDates(datePublished: string, dateModified: string, issues: SchemaIssue[]): void {
  const published = checkDate(issues, 'datePublished', 'datePublished', datePublished);
  const modified = checkDate(issues, 'dateModified', 'dateModified', dateModified);
  if (datePublished === '') {
    addIssue(issues, 'datePublished', 'warning', 'Add datePublished so search engines can show when the article came out.');
  }
  if (published === null || modified === null) return;
  if (happensBefore(modified, published)) {
    addIssue(issues, 'dateModified', 'error', 'dateModified is earlier than datePublished. Check both dates.');
  }
}

function buildArticleAuthors(authors: unknown, issues: SchemaIssue[]): JsonLd[] {
  const result: JsonLd[] = [];
  for (const { value, index } of filledEntries(authors)) {
    result.push(buildArticleAuthor(value, index, issues));
  }
  if (result.length === 0) {
    addIssue(issues, 'authors', 'warning', 'Add at least one author so search engines can credit the article.');
  }
  return result;
}

function buildArticleAuthor(author: unknown, index: number, issues: SchemaIssue[]): JsonLd {
  const name = cleanText(readField(author, 'name'));
  const url = cleanText(readField(author, 'url'));
  const number = index + 1;
  if (name === '') addIssue(issues, `authors[${index}].name`, 'error', `Author ${number} needs a name.`);
  checkUrl(issues, `authors[${index}].url`, `The URL of author ${number}`, url);
  return compact({ '@type': pickAuthorType(readField(author, 'type')), name, url });
}

function pickAuthorType(value: unknown): string {
  const type = cleanText(value);
  if (AUTHOR_TYPES.includes(type)) return type;
  return 'Person';
}

function buildPublisher(nameValue: unknown, logoValue: unknown, issues: SchemaIssue[]): JsonLd | undefined {
  const name = cleanText(nameValue);
  const logoUrl = cleanText(logoValue);
  checkUrl(issues, 'publisherLogoUrl', 'The publisher logo', logoUrl);
  const isEmpty = name === '' && logoUrl === '';
  if (isEmpty) return undefined;
  return compact({ '@type': 'Organization', name, logo: buildImageObject(logoUrl) });
}

function buildImageObject(url: string): JsonLd | undefined {
  if (url === '') return undefined;
  return { '@type': 'ImageObject', url };
}

/** FAQPage markup. Rows where both question and answer are blank are skipped. */
export function faqSchema(input: FaqInput | UnknownRecord = {}): SchemaResult {
  const issues: SchemaIssue[] = [];
  const questions: JsonLd[] = [];
  const firstIndexByQuestion = new Map<string, number>();
  for (const { value, index } of filledEntries(input.items)) {
    questions.push(buildFaqQuestion(value, index, issues));
    checkDuplicateQuestion(value, index, firstIndexByQuestion, issues);
    checkAnswerHtml(value, index, issues);
  }
  if (questions.length === 0) addIssue(issues, 'items', 'error', 'Add at least one question with its answer.');
  const json = compact({ '@context': CONTEXT, '@type': 'FAQPage', mainEntity: questions });
  return toResult(json, issues);
}

function buildFaqQuestion(item: unknown, index: number, issues: SchemaIssue[]): JsonLd {
  const question = cleanText(readField(item, 'question'));
  const answer = cleanText(readField(item, 'answer'));
  const number = index + 1;
  if (question === '') {
    addIssue(issues, `items[${index}].question`, 'error', `Question ${number} is empty. Write it or remove the row.`);
  }
  if (answer === '') {
    addIssue(issues, `items[${index}].answer`, 'error', `The answer to question ${number} is empty. Write it or remove the row.`);
  }
  return compact({ '@type': 'Question', name: question, acceptedAnswer: buildAnswerText(answer) });
}

function buildAnswerText(text: string): JsonLd | undefined {
  if (text === '') return undefined;
  return { '@type': 'Answer', text };
}

function checkDuplicateQuestion(
  item: unknown,
  index: number,
  firstIndexByQuestion: Map<string, number>,
  issues: SchemaIssue[]
): void {
  const key = cleanText(readField(item, 'question')).toLowerCase().replace(/\s+/g, ' ');
  if (key === '') return;
  const firstIndex = firstIndexByQuestion.get(key);
  if (firstIndex === undefined) {
    firstIndexByQuestion.set(key, index);
    return;
  }
  const message = `Question ${index + 1} repeats question ${firstIndex + 1}. Remove or merge the copy.`;
  addIssue(issues, `items[${index}].question`, 'warning', message);
}

function checkAnswerHtml(item: unknown, index: number, issues: SchemaIssue[]): void {
  const tags = findDisallowedTags(cleanText(readField(item, 'answer')));
  if (tags.length === 0) return;
  const tagList = tags.map((tag) => `<${tag}>`).join(', ');
  const message = `The answer to question ${index + 1} uses ${tagList}. Answers may contain only basic HTML: ${FAQ_ALLOWED_TAG_TEXT}. Remove the other tags.`;
  addIssue(issues, `items[${index}].answer`, 'warning', message);
}

function findDisallowedTags(html: string): string[] {
  const found = new Set<string>();
  for (const match of html.matchAll(/<\/?([a-zA-Z][a-zA-Z0-9-]*)\b[^<>]*>/g)) {
    const tag = match[1].toLowerCase();
    if (!FAQ_ALLOWED_TAGS.has(tag)) found.add(tag);
  }
  return [...found];
}

/** QAPage markup: accepted answers go to acceptedAnswer, the rest to suggestedAnswer. */
export function qaSchema(input: QaInput | UnknownRecord = {}): SchemaResult {
  const issues: SchemaIssue[] = [];
  const question = input.question;
  const name = cleanText(readField(question, 'name'));
  if (name === '') addIssue(issues, 'question.name', 'error', 'Add the question title.');
  const { accepted, suggested, count } = buildQaAnswers(input.answers, issues);
  const datePublished = cleanText(readField(question, 'datePublished'));
  checkDate(issues, 'question.datePublished', 'The question date', datePublished);
  const mainEntity = compact({
    '@type': 'Question',
    name,
    text: cleanText(readField(question, 'text')),
    answerCount: resolveAnswerCount(readField(question, 'answerCount'), count, issues),
    datePublished,
    author: buildPerson(readField(question, 'author'), 'question.author', 'the question', issues),
    acceptedAnswer: singleOrList(accepted),
    suggestedAnswer: suggested
  });
  const json: JsonLd = { '@context': CONTEXT, '@type': 'QAPage', mainEntity };
  return toResult(json, issues);
}

function buildQaAnswers(answers: unknown, issues: SchemaIssue[]): QaAnswers {
  const accepted: JsonLd[] = [];
  const suggested: JsonLd[] = [];
  for (const { value, index } of filledEntries(answers)) {
    const answer = buildQaAnswer(value, index, issues);
    if (readField(value, 'accepted') === true) accepted.push(answer);
    else suggested.push(answer);
  }
  const count = accepted.length + suggested.length;
  if (count === 0) addIssue(issues, 'answers', 'error', 'Add at least one answer.');
  if (accepted.length > 1) {
    const message = `${accepted.length} answers are marked as accepted. That is allowed, but check that you meant it.`;
    addIssue(issues, 'answers', 'warning', message);
  }
  return { accepted, suggested, count };
}

function buildQaAnswer(answer: unknown, index: number, issues: SchemaIssue[]): JsonLd {
  const number = index + 1;
  const field = `answers[${index}]`;
  const text = cleanText(readField(answer, 'text'));
  if (text === '') addIssue(issues, `${field}.text`, 'error', `Answer ${number} has no text.`);
  const url = cleanText(readField(answer, 'url'));
  checkUrl(issues, `${field}.url`, `The URL of answer ${number}`, url);
  const datePublished = cleanText(readField(answer, 'datePublished'));
  checkDate(issues, `${field}.datePublished`, `The date of answer ${number}`, datePublished);
  const upvoteLabel = `The upvote count of answer ${number}`;
  return compact({
    '@type': 'Answer',
    text,
    upvoteCount: parseCount(readField(answer, 'upvoteCount'), `${field}.upvoteCount`, upvoteLabel, issues),
    datePublished,
    url,
    author: buildPerson(readField(answer, 'author'), `${field}.author`, `answer ${number}`, issues)
  });
}

function resolveAnswerCount(value: unknown, answerTotal: number, issues: SchemaIssue[]): number {
  const count = parseCount(value, 'question.answerCount', 'The answer count', issues);
  if (count === undefined) return answerTotal;
  return count;
}

function parseCount(value: unknown, field: string, label: string, issues: SchemaIssue[]): number | undefined {
  const text = cleanText(value);
  if (text === '') return undefined;
  const count = Number(text);
  const isWholeNumber = Number.isInteger(count) && count >= 0;
  if (isWholeNumber) return count;
  addIssue(issues, field, 'error', `${label} must be a whole number, like 12.`);
  return undefined;
}

function buildPerson(author: unknown, field: string, owner: string, issues: SchemaIssue[]): JsonLd | undefined {
  const name = cleanText(readField(author, 'name'));
  const url = cleanText(readField(author, 'url'));
  if (name === '') addIssue(issues, `${field}.name`, 'warning', `Add the author name for ${owner}.`);
  checkUrl(issues, `${field}.url`, `The author URL for ${owner}`, url);
  const isEmpty = name === '' && url === '';
  if (isEmpty) return undefined;
  return compact({ '@type': 'Person', name, url });
}

/**
 * Wraps JSON-LD text in a script tag. "</" becomes "<\/" and "<!--" becomes "<!--",
 * so the content can never close the tag or open an HTML comment; both stay valid JSON.
 */
export function scriptTag(text: string | JsonLd): string {
  const json = toJsonText(text);
  const withoutClosingTags = json.replace(/<\//g, '<\\/');
  const safe = withoutClosingTags.replace(/<!--/g, '\\u003c!--');
  return `<script type="application/ld+json">\n${safe}\n</script>`;
}

function toJsonText(value: string | JsonLd): string {
  if (typeof value === 'string') return value;
  return JSON.stringify(value, null, 2);
}

function toResult(json: JsonLd, issues: SchemaIssue[]): SchemaResult {
  return { json, text: JSON.stringify(json, null, 2), issues };
}

function addIssue(issues: SchemaIssue[], field: string, severity: SchemaIssueSeverity, message: string): void {
  issues.push({ field, severity, message });
}

function isRecord(value: unknown): value is UnknownRecord {
  const isObject = typeof value === 'object' && value !== null;
  return isObject && !Array.isArray(value);
}

function readField(value: unknown, key: string): unknown {
  if (!isRecord(value)) return undefined;
  return value[key];
}

function cleanText(value: unknown): string {
  if (value === undefined || value === null) return '';
  return String(value).trim();
}

function singleOrList(list: JsonLd[]): JsonLd | JsonLd[] {
  if (list.length === 1) return list[0];
  return list;
}

function compact(fields: Record<string, JsonField>): JsonLd {
  const result: JsonLd = {};
  for (const [key, value] of Object.entries(fields)) {
    if (value === undefined) continue;
    if (!isEmptyValue(value)) result[key] = value;
  }
  return result;
}

function isEmptyValue(value: JsonValue): boolean {
  if (value === null) return true;
  if (typeof value === 'string') return value.trim() === '';
  if (Array.isArray(value)) return value.length === 0;
  return false;
}

// Rows left completely blank (a new empty row in a form) are skipped, keeping their original index.
function filledEntries(list: unknown): FilledEntry[] {
  if (!Array.isArray(list)) return [];
  const items: readonly unknown[] = list;
  const entries: FilledEntry[] = [];
  for (const [index, value] of items.entries()) {
    if (hasContent(value)) entries.push({ value, index });
  }
  return entries;
}

function hasContent(value: unknown): boolean {
  if (typeof value === 'string') return value.trim() !== '';
  if (typeof value === 'number') return Number.isFinite(value);
  if (typeof value === 'boolean') return value;
  if (value === null || typeof value !== 'object') return false;
  const children: readonly unknown[] = Object.values(value);
  return children.some(hasContent);
}

function checkUrl(issues: SchemaIssue[], field: string, label: string, url: string): void {
  if (url === '') return;
  if (isAbsoluteUrl(url)) return;
  addIssue(issues, field, 'error', `${label} must be a full URL, like https://example.com/page.`);
}

function isAbsoluteUrl(value: string): boolean {
  try {
    const url = new URL(value);
    return url.protocol === 'https:' || url.protocol === 'http:';
  } catch {
    return false;
  }
}

function checkDate(issues: SchemaIssue[], field: string, label: string, value: string): ParsedDate | null {
  if (value === '') return null;
  const parsed = parseIsoDate(value);
  if (parsed === null) {
    addIssue(issues, field, 'error', `${label} is not a valid ISO 8601 date. Use a format ${DATE_EXAMPLE}.`);
    return null;
  }
  const lacksZone = parsed.hasTime && !parsed.hasZone;
  if (lacksZone) {
    addIssue(issues, field, 'warning', `${label} has no time zone. Add one, like Z or +01:00, so the time is read correctly.`);
  }
  return parsed;
}

function parseIsoDate(value: string): ParsedDate | null {
  const match = ISO_DATE.exec(value);
  if (match === null) return null;
  const [, year, month, day, hour = '00', minute = '00', second = '00', zone] = match;
  const parts: DateParts = {
    year: Number(year),
    month: Number(month),
    day: Number(day),
    hour: Number(hour),
    minute: Number(minute),
    second: Number(second)
  };
  if (!hasValidParts(parts)) return null;
  const offsetMinutes = parseZoneOffset(zone);
  if (offsetMinutes === null) return null;
  const localTime = Date.UTC(parts.year, parts.month - 1, parts.day, parts.hour, parts.minute, parts.second);
  return {
    hasTime: match[4] !== undefined,
    hasZone: zone !== undefined,
    dateKey: `${year}-${month}-${day}`,
    timestamp: localTime - offsetMinutes * 60000
  };
}

function hasValidParts(parts: DateParts): boolean {
  const isMonthValid = parts.month >= 1 && parts.month <= 12;
  if (!isMonthValid) return false;
  const daysInMonth = new Date(Date.UTC(parts.year, parts.month, 0)).getUTCDate();
  const isDayValid = parts.day >= 1 && parts.day <= daysInMonth;
  const isClockValid = parts.hour <= 23 && parts.minute <= 59;
  const isSecondValid = parts.second <= 59;
  return isDayValid && isClockValid && isSecondValid;
}

// Returns the offset in minutes east of UTC, 0 when there is no zone, or null when the zone is out of range.
function parseZoneOffset(zone: string | undefined): number | null {
  if (zone === undefined || zone === 'Z') return 0;
  const digits = zone.slice(1).replace(':', '');
  const hours = Number(digits.slice(0, 2));
  const minutes = Number(digits.slice(2) || '0');
  const isInRange = hours <= 14 && minutes <= 59;
  if (!isInRange) return null;
  const offset = hours * 60 + minutes;
  if (zone.startsWith('-')) return -offset;
  return offset;
}

// When either value is a plain date, only the calendar days are compared.
function happensBefore(first: ParsedDate, second: ParsedDate): boolean {
  const comparesDaysOnly = !first.hasTime || !second.hasTime;
  if (comparesDaysOnly) return first.dateKey < second.dateKey;
  return first.timestamp < second.timestamp;
}
