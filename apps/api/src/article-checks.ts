import { createHash } from 'node:crypto';
import { matchesHost, youtubeVideoId, type ArticleTool } from '@ever-pinler/providers';
import { firstMention, mentions, words } from './content-rules.js';
import type { ArticleCheck, ArticleCover } from './schema.js';
import { toolChecks } from './tool-checks.js';

export const articleTitleMaxLength = 160;
export const metaDescriptionMaxLength = 320;
export const markdownMaxLength = 200_000;
export const articleSourceLimit = 50;

const titleShownLength = 60;
const metaShortLength = 70;
const metaShownLength = 160;
const shortArticleWords = 300;
const keywordLeadWords = 100;
const allowedSchemes = new Set(['http', 'https', 'mailto']);
const markdownLink = /\[[^\]]*\]\(\s*<?([^)\s>]+)>?(?:\s+["'][^"']*["'])?\s*\)/g;
const autoLink = /<([a-z][a-z0-9+.-]*:[^>\s]+)>/gi;
const unsafeTag = /<\s*(script|iframe|object|embed|style|form)\b/i;
const inlineHandler = /<[^>]+\son[a-z]+\s*=/i;
const figure = /\d+(?:[.,]\d+)?\s?%|[$€£¥]\s?\d|\b\d+(?:[.,]\d+)?\s?(?:percent|million|billion)\b/i;

export interface ArticleDraft {
  title: string;
  slug: string;
  metaDescription: string;
  markdown: string;
  sources: string[];
  cover?: ArticleCover | null;
  tool?: ArticleTool | null;
}

export interface CheckContext {
  keyword: string | null;
  avoid: string[];
  excludedCompetitors: string[];
  // The project domain, set when the site has other pages the article could link to.
  linkableDomain?: string | null;
  // The news story the article reports on, which it must link.
  storyUrl?: string | null;
  // The video the article is written from, which it must show.
  videoUrl?: string | null;
}

// The keys in the order a cover has when it is set, so the hashes stored then stay valid. The database hands a stored
// object back with its keys reordered.
function coverInSetOrder(cover: ArticleCover) {
  return { source: cover.source, url: cover.url, width: cover.width, height: cover.height, page: cover.page,
    title: cover.title, license: cover.license, licenseUrl: cover.licenseUrl, creator: cover.creator,
    attributionRequired: cover.attributionRequired, credit: cover.credit, alt: cover.alt };
}

// The approval binds this hash, so any change to what would be published needs a new approval.
export function articleHash(draft: ArticleDraft) {
  const fields: unknown[] = [draft.title, draft.slug, draft.metaDescription, draft.markdown, draft.sources];
  // Added only when set, so an article without a cover keeps the hash it had before covers existed.
  if (draft.cover) fields.push(coverInSetOrder(draft.cover));
  // A tool is added in its own slot, so a tool never reads as a cover. Its keys are listed in a fixed order because
  // the database hands back a stored object with its keys reordered.
  if (draft.tool) fields.push({ tool: { title: draft.tool.title, html: draft.tool.html, height: draft.tool.height } });
  return createHash('sha256').update(JSON.stringify(fields)).digest('hex');
}

export function linksIn(markdown: string) {
  const inline = [...markdown.matchAll(markdownLink)].map(match => match[1]!);
  const automatic = [...markdown.matchAll(autoLink)].map(match => match[1]!);
  return [...inline, ...automatic];
}

function withoutLinkTargets(markdown: string) {
  return markdown.replace(markdownLink, match => match.slice(0, match.indexOf('](') + 1));
}

export function wordCount(markdown: string) {
  const text = words(withoutLinkTargets(markdown));
  if (!text) return 0;
  return text.split(' ').length;
}

function leadWords(markdown: string) {
  return words(withoutLinkTargets(markdown)).split(' ').slice(0, keywordLeadWords).join(' ');
}

// A relative link stays on the site. An absolute one counts when its host is the project domain or under it. A link
// to a section of the same page counts as none.
export function linksToSite(markdown: string, domain: string) {
  const site = domain.toLowerCase();
  const base = 'https://' + site + '/';
  return linksIn(markdown).some(href => {
    if (href.trim().startsWith('#')) return false;
    const address = URL.parse(href, base);
    if (!address) return false;
    return matchesHost(address.hostname, site);
  });
}

function unsafeLink(link: string) {
  const scheme = /^([a-z][a-z0-9+.-]*):/i.exec(link.trim());
  if (!scheme) return false;
  return !allowedSchemes.has(scheme[1]!.toLowerCase());
}

// Paragraphs that give a figure with no link in them, when the article lists no source at all.
function unsourcedFigures(markdown: string, sources: string[]) {
  if (sources.length) return 0;
  const paragraphs = markdown.split(/\n\s*\n/);
  return paragraphs.filter(paragraph => figure.test(paragraph) && !linksIn(paragraph).length).length;
}

function mentionChecks(text: string, context: CheckContext): ArticleCheck[] {
  const checks: ArticleCheck[] = [];
  const competitor = firstMention(text, context.excludedCompetitors);
  if (competitor) {
    checks.push({ code: 'excluded-competitor', severity: 'blocking',
      message: 'Mentions "' + competitor + '", which the content settings exclude.' });
  }
  const topic = firstMention(text, context.avoid);
  if (topic) {
    checks.push({ code: 'avoided-topic', severity: 'blocking',
      message: 'Mentions "' + topic + '", a topic the content settings avoid.' });
  }
  return checks;
}

function safetyChecks(markdown: string): ArticleCheck[] {
  const checks: ArticleCheck[] = [];
  const unsafe = linksIn(markdown).find(unsafeLink);
  if (unsafe) {
    checks.push({ code: 'unsafe-link', severity: 'blocking',
      message: 'A link uses "' + unsafe.split(':')[0] + ':". Links may only use http, https or mailto.' });
  }
  const embedsCode = unsafeTag.test(markdown) || inlineHandler.test(markdown);
  if (embedsCode) {
    checks.push({ code: 'unsafe-html', severity: 'blocking',
      message: 'The body embeds a script, frame, form or event handler. Remove it before approval.' });
  }
  return checks;
}

function metadataChecks(draft: ArticleDraft): ArticleCheck[] {
  const checks: ArticleCheck[] = [];
  const meta = draft.metaDescription.trim();
  if (!meta) {
    checks.push({ code: 'missing-meta-description', severity: 'blocking',
      message: 'Write a meta description. Search results show it under the title.' });
  }
  const metaTooShort = meta.length > 0 && meta.length < metaShortLength;
  const metaTooLong = meta.length > metaShownLength;
  if (metaTooShort || metaTooLong) {
    checks.push({ code: 'meta-description-length', severity: 'warning',
      message: 'The meta description has ' + meta.length + ' characters. Results show about 70 to 160.' });
  }
  if (draft.title.length > titleShownLength) {
    checks.push({ code: 'long-title', severity: 'warning',
      message: 'The title has ' + draft.title.length + ' characters. Results cut titles past about 60.' });
  }
  return checks;
}

function structureChecks(draft: ArticleDraft, context: CheckContext): ArticleCheck[] {
  const checks: ArticleCheck[] = [];
  const count = wordCount(draft.markdown);
  if (count < shortArticleWords) {
    checks.push({ code: 'short-article', severity: 'warning', message: 'The article has only ' + count + ' words.' });
  }
  if (/^#\s/m.test(draft.markdown)) {
    checks.push({ code: 'extra-top-heading', severity: 'warning',
      message: 'The body has its own top heading. The title is already the page heading, so use ## for sections.' });
  }
  const needsSections = count >= shortArticleWords && !/^##\s/m.test(draft.markdown);
  if (needsSections) {
    checks.push({ code: 'no-sections', severity: 'warning', message: 'Split the article with ## section headings.' });
  }
  const keyword = context.keyword?.trim();
  const inTitle = keyword ? mentions(draft.title, keyword) : true;
  const inLead = keyword ? mentions(leadWords(draft.markdown), keyword) : true;
  if (!inTitle && !inLead) {
    checks.push({ code: 'keyword-missing', severity: 'warning',
      message: 'The query "' + keyword + '" appears in neither the title nor the first 100 words.' });
  }
  const figures = unsourcedFigures(draft.markdown, draft.sources);
  if (figures) {
    checks.push({ code: 'unsourced-figures', severity: 'warning',
      message: figures + ' paragraph(s) give a figure with no link, and the article lists no source.' });
  }
  const domain = context.linkableDomain;
  if (domain && !linksToSite(draft.markdown, domain)) {
    checks.push({ code: 'no-internal-links', severity: 'warning',
      message: 'The article links to no other page of ' + domain + '. Link the pages that help the reader.' });
  }
  return checks;
}

function withoutFragment(address: string) {
  const url = URL.parse(address);
  if (!url) return null;
  url.hash = '';
  return url.href;
}

export function linksTo(markdown: string, address: string) {
  const wanted = withoutFragment(address);
  if (!wanted) return false;
  return linksIn(markdown).some(href => withoutFragment(href.trim()) === wanted);
}

// A line holding only the video's address shows the player, as a Markdown link to it does.
function showsVideo(markdown: string, address: string) {
  const wanted = youtubeVideoId(address);
  if (!wanted) return false;
  const bare = markdown.split('\n').map(line => line.trim()).filter(line => /^https?:\/\/\S+$/.test(line));
  return [...linksIn(markdown), ...bare].some(href => youtubeVideoId(href.trim()) === wanted);
}

function sourceChecks(draft: ArticleDraft, context: CheckContext): ArticleCheck[] {
  const video = context.videoUrl;
  if (video && !showsVideo(draft.markdown, video)) {
    return [{ code: 'source-missing', severity: 'blocking', message: 'The article does not show the video it is written '
      + 'from (' + video + '). Put its address alone on a line after the opening paragraph.' }];
  }
  const story = context.storyUrl;
  if (!story || linksTo(draft.markdown, story)) return [];
  return [{ code: 'source-missing', severity: 'blocking',
    message: 'The article does not link the story it reports on (' + story + '). Link it where the article first uses it.' }];
}

// Blocking checks hold the approval. Warnings are shown and left to the person.
export function articleChecks(draft: ArticleDraft, context: CheckContext): ArticleCheck[] {
  const published = [draft.title, draft.metaDescription, draft.markdown, draft.tool?.title ?? '', draft.tool?.html ?? '']
    .join('\n');
  let tool: ArticleCheck[] = [];
  if (draft.tool) tool = toolChecks(draft.tool);
  const checks = [
    ...mentionChecks(published, context),
    ...safetyChecks(draft.markdown),
    ...tool,
    ...metadataChecks(draft),
    ...sourceChecks(draft, context),
    ...structureChecks(draft, context),
  ];
  const blocking = checks.filter(check => check.severity === 'blocking');
  const warnings = checks.filter(check => check.severity === 'warning');
  return [...blocking, ...warnings];
}

export function blockingChecks(checks: ArticleCheck[]) {
  return checks.filter(check => check.severity === 'blocking');
}
