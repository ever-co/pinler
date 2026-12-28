import { linksIn } from './article-checks.js';
import { words } from './content-rules.js';

export const suggestedLinkLimit = 5;

// Words that say nothing about what a page covers, in titles and in addresses.
const fillerWords = new Set(['the', 'and', 'for', 'with', 'from', 'your', 'you', 'our', 'are', 'how', 'what', 'why',
  'when', 'which', 'who', 'that', 'this', 'into', 'about', 'can', 'does', 'its', 'all', 'more', 'best', 'top', 'guide',
  'www', 'html', 'htm', 'php', 'aspx', 'index', 'page', 'pages', 'blog', 'post', 'posts', 'article', 'articles', 'amp']);

export interface LinkCandidate {
  url: string;
  title: string | null;
  clicks: number | null;
}

export interface LinkSuggestion extends LinkCandidate {
  shared: string[];
}

// "Policies" and "policy", "salons" and "salon" name the same thing.
function singular(word: string) {
  if (word.length < 5) return word;
  if (word.endsWith('ies')) return word.slice(0, -3) + 'y';
  const plural = word.endsWith('s') && !word.endsWith('ss');
  if (plural) return word.slice(0, -1);
  return word;
}

export function termsOf(text: string) {
  const terms = new Set<string>();
  for (const word of words(text).split(' ')) {
    const term = singular(word);
    const long = term.length > 2;
    const meaningful = long && !fillerWords.has(term) && !/^\d+$/.test(term);
    if (meaningful) terms.add(term);
  }
  return terms;
}

function decoded(path: string) {
  try {
    return decodeURIComponent(path);
  } catch {
    return path;
  }
}

// An address names its page in its path: /guides/salon-no-shows reads as "guides salon no shows".
function addressWords(url: string) {
  const address = URL.parse(url);
  if (!address) return '';
  return decoded(address.pathname).replace(/[-_/.]+/g, ' ');
}

function pageTerms(page: LinkCandidate) {
  return termsOf((page.title ?? '') + ' ' + addressWords(page.url));
}

// The same page whatever the fragment, the case of the host or a trailing slash.
export function pageKey(href: string, base?: string) {
  const address = URL.parse(href, base);
  if (!address) return null;
  const web = address.protocol === 'https:' || address.protocol === 'http:';
  if (!web) return null;
  address.hash = '';
  const path = address.pathname.replace(/\/+$/, '');
  return address.hostname + path + address.search;
}

export function linkedPages(markdown: string, base: string) {
  const keys = new Set<string>();
  for (const href of linksIn(markdown)) {
    const key = pageKey(href, base);
    if (key) keys.add(key);
  }
  return keys;
}

function byRelevance(a: LinkSuggestion, b: LinkSuggestion) {
  const shared = b.shared.length - a.shared.length;
  if (shared !== 0) return shared;
  const clicks = (b.clicks ?? 0) - (a.clicks ?? 0);
  if (clicks !== 0) return clicks;
  return a.url.localeCompare(b.url);
}

// The pages that share the most words with the topic, skipping the ones already linked or left out.
export function suggestLinks(topic: string, candidates: LinkCandidate[], skip: Set<string>, limit = suggestedLinkLimit) {
  const wanted = termsOf(topic);
  const seen = new Set<string>();
  const suggestions: LinkSuggestion[] = [];
  for (const page of candidates) {
    const key = pageKey(page.url);
    if (!key) continue;
    if (skip.has(key) || seen.has(key)) continue;
    seen.add(key);
    const shared = [...pageTerms(page)].filter(term => wanted.has(term));
    if (shared.length) suggestions.push({ ...page, shared });
  }
  return suggestions.sort(byRelevance).slice(0, limit);
}
