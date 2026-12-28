import { mentions, textKey } from './content-rules.js';

export const buyerQuestionLimits = {
  questions: 50,
  questionLength: 300,
  competitors: 10,
  suggestions: 50,
  defaultSuggestions: 15,
};

export type SuggestionSource = 'keyword' | 'category' | 'competitor';
export interface QuestionSuggestion {
  question: string;
  source: SuggestionSource;
  basis: string;
  runId: string | null;
  volume: number | null;
}

export interface KeywordIdea {
  keyword: string;
  volume: number | null;
  score: number;
  runId: string;
}

export interface SuggestionInput {
  keywords: KeywordIdea[];
  categories: string[];
  kind: string | null;
  competitors: string[];
  brandTerms: string[];
  saved: string[];
  language: string;
  limit: number;
}

const questionWords = new Set(['how', 'what', 'which', 'why', 'where', 'who', 'when', 'can', 'is', 'are', 'does', 'do',
  'should', 'will', 'could']);
const rankingWords = /^(best|top)\s+/i;
const hostPattern = /^(?=.{1,253}$)[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)+$/;
const kindNouns: Record<string, string> = {
  'mcp-server': 'MCP server', 'ai-agent': 'AI agent', library: 'library', cli: 'command-line tool',
  'developer-tool': 'developer tool', 'web-app': 'web app', saas: 'software', api: 'API', dataset: 'dataset',
  plugin: 'plugin', 'mobile-app': 'mobile app', 'desktop-app': 'desktop app', template: 'template',
};

export function questionText(text: string) {
  return text.trim().replace(/\s+/g, ' ');
}

// Two questions that differ only in case, punctuation or a year are the same question; the first wording is kept.
export function uniqueQuestions(list: string[]) {
  const seen = new Set<string>();
  const kept: string[] = [];
  for (const item of list) {
    const question = questionText(item);
    const key = textKey(question);
    if (!key || seen.has(key)) continue;
    seen.add(key);
    kept.push(question);
  }
  return kept;
}

// A competitor is kept as its site's host, so "https://www.acme.com/pricing" and "acme.com" are the same competitor.
export function competitorHost(value: string) {
  const trimmed = value.trim().toLowerCase();
  if (!trimmed) return null;
  const withScheme = /^[a-z][a-z0-9+.-]*:\/\//.test(trimmed);
  let address = trimmed;
  if (!withScheme) address = 'https://' + trimmed;
  let host: string;
  try {
    host = new URL(address).hostname;
  } catch {
    return null;
  }
  const bare = host.replace(/^www\./, '').replace(/\.$/, '');
  if (!hostPattern.test(bare)) return null;
  return bare;
}

export function uniqueCompetitors(list: string[]) {
  const hosts: string[] = [];
  for (const item of list) {
    const host = competitorHost(item);
    if (!host || hosts.includes(host)) continue;
    hosts.push(host);
  }
  return hosts;
}

function capitalized(text: string) {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

function firstWord(text: string) {
  return text.split(' ')[0]!.toLowerCase();
}

function asked(keyword: string) {
  const question = capitalized(keyword);
  if (question.endsWith('?')) return question;
  return question + '?';
}

function isQuestion(keyword: string) {
  return questionWords.has(firstWord(keyword));
}

function bestOf(subject: string) {
  const plain = subject.replace(rankingWords, '');
  return 'What is the best ' + plain + '?';
}

function lowerUnlessAcronym(text: string) {
  return text.split(' ').map(word => {
    const acronym = word.length > 1 && word === word.toUpperCase();
    if (acronym) return word;
    return word.toLowerCase();
  }).join(' ');
}

function categoryPhrase(category: string, kind: string | null) {
  const subject = lowerUnlessAcronym(questionText(category));
  if (!kind) return subject;
  const noun = kindNouns[kind];
  if (!noun) return subject;
  const nounAlready = subject.toLowerCase().endsWith(noun.toLowerCase());
  if (nounAlready) return subject;
  return subject + ' ' + noun;
}

function keywordQuestion(idea: KeywordIdea, english: boolean): QuestionSuggestion {
  const keyword = questionText(idea.keyword);
  let question = capitalized(keyword);
  if (english && isQuestion(keyword)) question = asked(keyword);
  if (english && !isQuestion(keyword)) question = bestOf(keyword);
  return { question, source: 'keyword', basis: keyword, runId: idea.runId, volume: idea.volume };
}

function byScore(a: KeywordIdea, b: KeywordIdea) {
  return b.score - a.score;
}

// Questions a buyer would ask an assistant without knowing the product: the project's own keywords first when they are
// already questions, then its categories, then alternatives to each competitor, then the remaining keywords. Nothing
// that names the product is suggested, since such a question measures recall of the brand and not discovery.
export function suggestQuestions(input: SuggestionInput) {
  const english = input.language.toLowerCase().startsWith('en');
  const ranked = [...input.keywords].sort(byScore);
  const questionShaped = ranked.filter(idea => isQuestion(questionText(idea.keyword)));
  const others = ranked.filter(idea => !isQuestion(questionText(idea.keyword)));
  const candidates: QuestionSuggestion[] = questionShaped.map(idea => keywordQuestion(idea, english));
  if (english) {
    for (const category of input.categories) {
      const phrase = categoryPhrase(category, input.kind);
      candidates.push({ question: bestOf(phrase), source: 'category', basis: category, runId: null, volume: null });
    }
    for (const competitor of input.competitors) {
      const question = 'What are the best alternatives to ' + competitor + '?';
      candidates.push({ question, source: 'competitor', basis: competitor, runId: null, volume: null });
    }
  }
  candidates.push(...others.map(idea => keywordQuestion(idea, english)));
  const seen = new Set(input.saved.map(textKey));
  const kept: QuestionSuggestion[] = [];
  for (const candidate of candidates) {
    if (kept.length >= input.limit) break;
    const tooLong = candidate.question.length > buyerQuestionLimits.questionLength;
    const namesProduct = input.brandTerms.some(term => mentions(candidate.question, term));
    const key = textKey(candidate.question);
    if (tooLong || namesProduct || !key || seen.has(key)) continue;
    seen.add(key);
    kept.push(candidate);
  }
  return kept;
}

export interface ProductTerms {
  name: string | null;
  hosts: string[];
  repository: string | null;
}

export interface PageFindings {
  linksProduct: boolean;
  mentionsProduct: boolean;
  competitorsLinked: string[];
  competitorsMentioned: string[];
}

function hostMatches(host: string, site: string) {
  return host === site || host.endsWith('.' + site);
}

function insideRepository(link: string, repository: string) {
  if (link === repository) return true;
  return ['/', '?', '#'].some(separator => link.startsWith(repository + separator));
}

function linkedHosts(html: string, base: string) {
  const hosts = new Set<string>();
  const links: string[] = [];
  for (const match of html.matchAll(/\bhref\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))/gi)) {
    const raw = match[1] ?? match[2] ?? match[3] ?? '';
    let address: URL;
    try {
      address = new URL(raw.replaceAll('&amp;', '&'), base);
    } catch {
      continue;
    }
    if (address.protocol !== 'http:' && address.protocol !== 'https:') continue;
    hosts.add(address.hostname.toLowerCase().replace(/^www\./, ''));
    links.push(address.toString().toLowerCase());
  }
  return { hosts: [...hosts], links };
}

function visibleText(html: string) {
  const withoutCode = html.replace(/<(script|style|noscript|template)\b[\s\S]*?<\/\1\s*>/gi, ' ');
  return withoutCode.replace(/<[^>]+>/g, ' ').replace(/&nbsp;/g, ' ').replace(/&amp;/g, '&');
}

// What a cited page says about the product and its competitors. A link counts when it points at the product's site or
// repository; a mention counts when the visible text names the product, its site or its repository as whole words.
export function pageFindings(html: string, base: string, product: ProductTerms, competitors: string[]): PageFindings {
  const { hosts, links } = linkedHosts(html, base);
  const text = visibleText(html);
  const repository = product.repository?.toLowerCase() ?? null;
  const linksSite = hosts.some(host => product.hosts.some(site => hostMatches(host, site)));
  const linksRepository = repository !== null && links.some(link => insideRepository(link, repository));
  const terms = [...product.hosts];
  if (product.name) terms.push(product.name);
  if (repository) terms.push(repository.replace(/^https:\/\//, ''));
  const mentionsProduct = terms.some(term => mentions(text, term));
  const competitorsLinked = competitors.filter(site => hosts.some(host => hostMatches(host, site)));
  const competitorsMentioned = competitors.filter(site => mentions(text, site));
  return { linksProduct: linksSite || linksRepository, mentionsProduct, competitorsLinked, competitorsMentioned };
}
