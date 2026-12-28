import { load } from 'cheerio';
import { httpUrl } from './contracts.js';
import { crawler, type PageFetch } from './crawler.js';
import { separateBlocks, textLines } from './page-text.js';

const minimumStoryText = 600;
export const storyTextLimit = 12_000;
export const visibleTextLimit = 24_000;
const leftOut = 'script, style, noscript, template, nav, header, footer, aside, form, button, svg, iframe';
const hidden = 'script, style, noscript, template, nav, aside, form, button, svg, iframe';

export class StoryReadError extends Error {}

export interface StoryText {
  url: string;
  title: string | null;
  text: string;
}

export interface StoryReadOptions {
  fetchResource?: PageFetch;
  signal?: AbortSignal;
}

function compact(value: string) {
  return value.replace(/\s+/g, ' ').trim();
}

function cut(parts: string[], limit = storyTextLimit) {
  const kept: string[] = [];
  let length = 0;
  for (const part of parts) {
    if (length + part.length > limit) break;
    kept.push(part);
    length += part.length + 2;
  }
  return kept.join('\n\n');
}

// The readable text of a story page: its headings, paragraphs and list items, without the site's navigation and
// widgets. The article element wins over main, and main over the whole body.
export function storyText(html: string) {
  const page = load(html);
  page(leftOut).remove();
  let root = page('article').first();
  if (!root.length) root = page('main').first();
  if (!root.length) root = page('body');
  const parts: string[] = [];
  root.find('h1, h2, h3, p, li').each((_, element) => {
    const block = page(element);
    const holdsBlocks = block.find('p, li').length > 0;
    if (holdsBlocks) return;
    const text = compact(block.text());
    if (text) parts.push(text);
  });
  return { title: compact(page('title').first().text()) || null, text: cut(parts) };
}

// The text a reader sees on a page, block by block: every heading, paragraph, list and table of its body, without the
// site's navigation and widgets. The header and footer of an article stay, those of the site go.
export function visibleText(html: string) {
  const page = load(html);
  page(hidden).remove();
  const siteParts = page('header, footer').filter((_, element) => page(element).parents('article, main').length === 0);
  siteParts.remove();
  separateBlocks(page);
  return cut(textLines(page('body').text()), visibleTextLimit);
}

function storyHost(url: URL) {
  return url.hostname.toLowerCase().replace(/^www\./, '');
}

function readFailure(error: unknown) {
  const message = error instanceof Error ? error.message : '';
  if (message.includes('disallowed by robots.txt')) return 'The publisher does not let Pinler read this story (robots.txt).';
  if (message.includes('project domain')) return 'The story page moved to another site. Pick another story.';
  if (message.includes('2 MB')) return 'The story page is larger than Pinler reads.';
  return 'Pinler could not reach the story page. Try again later or pick another story.';
}

// Reads a news story the way the audit crawler reads a site: robots.txt first, public addresses only, 2 MB at most.
export async function readStory(address: string, options: StoryReadOptions = {}): Promise<StoryText> {
  const start = httpUrl(address);
  const site = crawler(storyHost(start), options.fetchResource, options.signal);
  let page;
  try {
    page = await site.get(start);
  } catch (error) {
    throw new StoryReadError(readFailure(error));
  }
  if (page.status !== 200) throw new StoryReadError('The story page answered HTTP ' + page.status + '.');
  const type = page.headers.get('content-type') ?? '';
  const notPage = type !== '' && !type.includes('html');
  if (notPage) throw new StoryReadError('The story address is not a web page.');
  const story = storyText(page.body);
  if (story.text.length < minimumStoryText) {
    throw new StoryReadError('The story page shows too little text to write from. It may need a subscription. Pick another story.');
  }
  return { url: page.url.href, title: story.title, text: story.text };
}
