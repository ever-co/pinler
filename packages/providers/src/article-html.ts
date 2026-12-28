import { micromark, parse, postprocess, preprocess } from 'micromark';
import { gfm, gfmHtml } from 'micromark-extension-gfm';

export interface ArticleTool {
  title: string;
  html: string;
  height: number;
}

export interface ArticleHtmlOptions {
  // Says which web addresses the article's links mark nofollow. Links to other schemes and relative links never are.
  nofollow?: (url: URL) => boolean;
  // A video line becomes a player, or stays its address on its own line for a site that embeds addresses itself.
  videos?: 'player' | 'address';
  // A mini-tool shown after the opening paragraph.
  tool?: ArticleTool | null;
}

// No network, no outside file, no form target: the tool works only with what the visitor types into it. Evaluating text
// as code gives a script nothing an inline script does not already have, and lets a calculator read an expression.
const toolPolicy = "default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval'; style-src 'unsafe-inline'; img-src data:; "
  + "font-src data:; form-action 'none'; base-uri 'none'";
const nestingTag = /<(\/?)(blockquote|ul|ol|li|table|details|figure|div|section|aside)\b[^>]*>|<\/p>/gi;

const linkTag = /<a href="([^"]*)"/g;
const linkParagraph = /<p><a href="([^"]*)">([^<]*)<\/a><\/p>/g;
const videoIdPattern = /^[A-Za-z0-9_-]{11}$/;
const youtubeHosts = new Set(['www.youtube.com', 'youtube.com', 'm.youtube.com']);
const playerFeatures = 'accelerometer; clipboard-write; encrypted-media; gyroscope; picture-in-picture; web-share';

function webAddress(href: string) {
  let absolute = href;
  if (href.startsWith('//')) absolute = 'https:' + href;
  let url: URL;
  try {
    url = new URL(absolute);
  } catch {
    return null;
  }
  const web = url.protocol === 'http:' || url.protocol === 'https:';
  if (!web) return null;
  return url;
}

function youtubePathId(url: URL) {
  if (url.pathname === '/watch') return url.searchParams.get('v');
  const [, kind, id] = url.pathname.split('/');
  const embedded = kind === 'shorts' || kind === 'embed' || kind === 'live';
  if (!embedded) return null;
  return id ?? null;
}

// The id of a YouTube video address: a watch page, a short link, a Short, a live page or an embed address.
export function youtubeVideoId(address: string) {
  const url = webAddress(address);
  if (!url) return null;
  let id: string | null = null;
  if (url.hostname === 'youtu.be') id = url.pathname.slice(1);
  if (youtubeHosts.has(url.hostname)) id = youtubePathId(url);
  if (!id || !videoIdPattern.test(id)) return null;
  return id;
}

export function youtubeWatchAddress(id: string) {
  return 'https://www.youtube.com/watch?v=' + id;
}

// A paragraph holding only a video link, written bare or as [title](address), is the video's place in the article.
// The link text is already escaped, so it can serve as the player's title.
function videoBlock(paragraph: string, href: string, text: string, videos: 'player' | 'address') {
  const address = href.replaceAll('&amp;', '&');
  const id = youtubeVideoId(address);
  if (!id) return paragraph;
  if (videos === 'address') return '<p>' + youtubeWatchAddress(id) + '</p>';
  let title = text;
  if (text === href) title = 'Video';
  return '<figure class="pinler-video"><iframe src="https://www.youtube-nocookie.com/embed/' + id + '" title="' + title
    + '" width="560" height="315" loading="lazy" allow="' + playerFeatures + '" '
    + 'referrerpolicy="strict-origin-when-cross-origin" allowfullscreen></iframe></figure>';
}

function withVideos(html: string, videos: 'player' | 'address') {
  return html.replace(linkParagraph, (paragraph: string, href: string, text: string) =>
    videoBlock(paragraph, href, text, videos));
}

function markdownHtml(markdown: string) {
  return micromark(markdown, { extensions: [gfm()], htmlExtensions: [gfmHtml()] });
}

// The page a mini-tool runs in. Its policy comes first in the head, so nothing in the tool can come before it.
export function toolDocument(html: string) {
  return '<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="'
    + toolPolicy + '"><meta name="viewport" content="width=device-width, initial-scale=1"></head><body>' + html
    + '</body></html>';
}

export type ToolFrameAttribute = readonly [name: string, value: string | number];

// The frame has no same origin, so the tool cannot reach the site's cookies, storage or page, and it gets no forms,
// popups, dialogs or top navigation. Every output that shows the tool writes these attributes, in this order.
export function toolFrameAttributes(tool: ArticleTool): ToolFrameAttribute[] {
  return [['sandbox', 'allow-scripts'], ['srcdoc', toolDocument(tool.html)], ['title', tool.title], ['width', '100%'],
    ['height', tool.height], ['loading', 'lazy'], ['referrerpolicy', 'no-referrer']];
}

function htmlAttribute([name, value]: ToolFrameAttribute) {
  return name + '="' + escapeHtml(String(value)) + '"';
}

export function toolFrame(tool: ArticleTool) {
  const attributes = toolFrameAttributes(tool).map(htmlAttribute);
  return '<figure class="pinler-tool"><iframe ' + attributes.join(' ') + '></iframe></figure>\n';
}

// The end of each paragraph that sits directly in the article, so the tool never lands in a quote, list or table.
function* directParagraphEnds(html: string) {
  let depth = 0;
  for (const match of html.matchAll(nestingTag)) {
    const [tag, closing, name] = match;
    const paragraphEnd = !name;
    if (paragraphEnd && depth === 0) yield match.index + tag.length;
    if (paragraphEnd) continue;
    if (closing) depth = Math.max(0, depth - 1);
    if (!closing) depth += 1;
  }
}

function openingParagraphEnd(html: string) {
  const first = directParagraphEnds(html).next();
  if (first.done) return -1;
  return first.value;
}

// A paragraph holding only a video link becomes a player, so the tool goes after the next paragraph.
function playerParagraph(paragraph: string) {
  return withVideos(paragraph, 'player') !== paragraph;
}

// Which paragraph directly in the article the tool follows, counted from 0, or -1 when it comes first.
function openingParagraphIndex(html: string) {
  let index = 0;
  for (const end of directParagraphEnds(html)) {
    const start = html.lastIndexOf('<p>', end);
    const paragraph = html.slice(start, end);
    if (!playerParagraph(paragraph)) return index;
    index += 1;
  }
  return -1;
}

type Extension = ReturnType<typeof gfm>;

function markdownEvents(markdown: string, extensions: Extension[]) {
  const chunks = preprocess()(markdown, undefined, true);
  return postprocess(parse({ extensions }).document().write(chunks));
}

// MDX has no HTML, no addresses in angle brackets and no code marked by its indent.
const readAsMdx: Extension = { disable: { null: ['autolink', 'codeIndented', 'htmlFlow', 'htmlText'] } };

// A component or an expression on a line of its own is no text, so a block can start right behind it. The markers of
// quotes, lists and notes can stand before it.
const componentLine = /^(?:[ \t>*+.)\d-]|\[\^(?:\\[^]|[^\]\\])*\]:)*[<{]/;

function linesInBlocks(markdown: string, extensions: Extension[]) {
  const lines = markdown.split(/\r\n|\n|\r/);
  const inside = new Set<number>();
  for (const [kind, token] of markdownEvents(markdown, extensions)) {
    const text = token.type === 'paragraph' || token.type === 'setextHeading';
    const code = token.type === 'codeFenced';
    if (kind === 'exit' || !(text || code)) continue;
    if (code) inside.add(token.start.line);
    for (let line = token.start.line + 1; line <= token.end.line; line += 1) {
      if (text && componentLine.test(lines[line - 2]!)) break;
      inside.add(line);
    }
  }
  return inside;
}

// The lines MDX reads as part of a block that began above them, counted from 1: all lines of fenced code, and every
// line of a paragraph or a heading but its first. A site can read MDX with the extensions of GitHub or without them,
// so both readings count.
export function mdxLinesInBlocks(markdown: string) {
  const without = linesInBlocks(markdown, [readAsMdx]);
  const inside = [...linesInBlocks(markdown, [gfm(), readAsMdx])];
  return new Set(inside.filter(line => without.has(line)));
}

// How MDX reads a character: as text, as code between backticks, in which it can still start a line, or as part of a
// block of code or of an address, in which no expression and no component can start.
const enum Part { Text, CodeInText, Closed }

// An address in the text without marks around it is one with the extensions of GitHub.
const partOfToken = new Map<string, Part>([['codeText', Part.CodeInText], ['codeFenced', Part.Closed],
  ['literalAutolink', Part.Closed]]);

// preprocess drops a byte order mark, and its offsets do not count it.
const byteOrderMark = '\uFEFF';

function mdxParts(markdown: string, extensions: Extension[]) {
  const parts = new Uint8Array(markdown.length);
  const addressEnds = new Set<number>();
  const dropped = Number(markdown.startsWith(byteOrderMark));
  for (const [kind, token] of markdownEvents(markdown, extensions)) {
    const type: string = token.type;
    const part = partOfToken.get(type);
    if (kind === 'exit' || part === undefined) continue;
    const end = token.end.offset + dropped;
    parts.fill(part, token.start.offset + dropped, end);
    if (type === 'literalAutolink') addressEnds.add(end);
  }
  return { parts, addressEnds };
}

function startsLine(markdown: string, offset: number) {
  let start = offset;
  while (' \t>'.includes(markdown.charAt(start - 1)) && start > 0) start -= 1;
  return start === 0 || '\r\n'.includes(markdown[start - 1]!);
}

export interface MdxMarks {
  // Whether MDX reads a brace or < at this offset as code of its own when it stands there bare.
  reads: (offset: number) => boolean;
  // Whether an address without marks around it ends here. It takes a backslash in, so that one escapes nothing.
  endsAddress: (offset: number) => boolean;
}

// How MDX reads the braces and < of a text. A component or an expression that starts a line ends the paragraph above
// it, and with it code between backticks. A site can read MDX with the extensions of GitHub or without them, so a mark
// that is code in only one of the two readings counts.
export function mdxMarks(markdown: string): MdxMarks {
  const readings = [mdxParts(markdown, [readAsMdx]), mdxParts(markdown, [gfm(), readAsMdx])];
  return {
    reads: offset => readings.some(({ parts }) => {
      if (parts[offset] === Part.CodeInText) return startsLine(markdown, offset);
      return parts[offset] === Part.Text;
    }),
    endsAddress: offset => readings.some(({ addressEnds }) => addressEnds.has(offset)),
  };
}

// The end of each paragraph that sits directly in the Markdown, as offsets into it. The only token open around such a
// paragraph is its content; a paragraph in a quote, a list or a footnote also sits in that container.
function directMarkdownParagraphEnds(markdown: string) {
  const ends: number[] = [];
  let open = 0;
  for (const [kind, token] of markdownEvents(markdown, [gfm()])) {
    if (kind === 'exit') {
      open -= 1;
      continue;
    }
    const direct = token.type === 'paragraph' && open === 1;
    if (direct) ends.push(token.end.offset);
    open += 1;
  }
  return ends;
}

// Where a file that keeps the article's Markdown shows the mini-tool: the offset right after the paragraph the HTML
// with video players shows it after, or -1 when it comes first. The HTML has one <p> for each paragraph directly in the
// article, in order, so the n-th one in the HTML is the n-th one in the Markdown.
export function toolOffset(markdown: string) {
  const index = openingParagraphIndex(markdownHtml(markdown));
  if (index === -1) return -1;
  const end = directMarkdownParagraphEnds(markdown).at(index);
  if (end === undefined) return -1;
  return end;
}

function withTool(html: string, tool: ArticleTool) {
  const frame = toolFrame(tool);
  const end = openingParagraphEnd(html);
  if (end === -1) return frame + html;
  let after = end;
  if (html.startsWith('\n', end)) after = end + 1;
  return html.slice(0, after) + frame + html.slice(after);
}

// Turns an article's Markdown into HTML for a CMS. HTML written inside the Markdown is escaped, so an article
// can only ever produce the markup Markdown itself describes, and the video players and mini-tool Pinler adds.
export function articleHtml(markdown: string, options: ArticleHtmlOptions = {}) {
  const videos = options.videos ?? 'player';
  let html = withVideos(markdownHtml(markdown), videos);
  if (options.tool) html = withTool(html, options.tool);
  const { nofollow } = options;
  if (!nofollow) return html;
  // Since raw HTML is escaped, every link tag left in the output is one the Markdown made.
  return html.replace(linkTag, (tag: string, href: string) => {
    const url = webAddress(href);
    if (!url) return tag;
    if (!nofollow(url)) return tag;
    return tag + ' rel="nofollow"';
  });
}

// For fields a CMS renders as HTML but that hold plain text, such as a WordPress title.
export function escapeHtml(text: string) {
  return text.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');
}
