import { createHash } from 'node:crypto';
import { mdxLinesInBlocks, mdxMarks, toolFrame, toolFrameAttributes, toolOffset, type ArticleTool, type MdxMarks,
  type ToolFrameAttribute } from '@ever-pinler/providers';
import type { ArticleCover, ArticleExtension } from './schema.js';

export interface ArticleFileFields {
  title: string;
  description: string;
  slug: string;
  language: string;
  date: string;
  updated: string | null;
  url: string | null;
  cover: ArticleCover | null;
  markdown: string;
  tool: ArticleTool | null;
}

const repositoryPattern = /^[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})\/[A-Za-z0-9._-]{1,100}$/;
const segmentPattern = /^[A-Za-z0-9._@()+-]+$/;
const branchPattern = /^[A-Za-z0-9._/-]+$/;
const branchMaxLength = 200;
const folderMaxLength = 300;

export class FileRuleError extends Error {}

export function checkedRepository(value: string) {
  const repository = value.trim();
  const named = repositoryPattern.test(repository);
  const name = repository.split('/')[1];
  const dotsOnly = name === '.' || name === '..';
  if (!named || dotsOnly) throw new FileRuleError('Enter the repository as owner/name, for example acme/website.');
  // GitHub ignores case in repository names. One spelling keeps a changed capital from reading as another repository.
  return repository.toLowerCase();
}

function hiddenOrUp(segment: string) {
  const up = segment === '.' || segment === '..';
  const git = segment.toLowerCase() === '.git';
  return up || git;
}

// A folder inside the repository, without leading or trailing slashes. Empty means the repository root.
export function checkedFolder(value: string) {
  const folder = value.trim().replace(/^\/+|\/+$/g, '');
  if (!folder) return '';
  if (folder.length > folderMaxLength) throw new FileRuleError('Keep the folder under ' + folderMaxLength + ' characters.');
  const segments = folder.split('/');
  const allowed = segments.every(segment => segmentPattern.test(segment) && !hiddenOrUp(segment));
  if (!allowed) {
    throw new FileRuleError('Use a folder inside the repository, for example content/blog, with letters, digits, dots, '
      + 'hyphens and underscores.');
  }
  return folder;
}

// The branch the site builds from. The rules are a strict subset of what git accepts in a branch name.
export function checkedBranch(value: string) {
  const branch = value.trim();
  const characters = branchPattern.test(branch) && branch.length <= branchMaxLength;
  const badStart = branch.startsWith('-') || branch.startsWith('/') || branch.startsWith('.');
  const badEnd = branch.endsWith('/') || branch.endsWith('.') || branch.endsWith('.lock');
  const badParts = branch.includes('..') || branch.includes('//') || branch.includes('/.');
  if (!characters || badStart || badEnd || badParts) throw new FileRuleError('Enter a valid branch name, for example main.');
  return branch;
}

export function articlePath(folder: string, slug: string, extension: ArticleExtension) {
  const file = slug + '.' + extension;
  if (!folder) return file;
  return folder + '/' + file;
}

// A branch per pull request, so a branch left after an earlier pull request is never rewritten.
export function syncBranch(slug: string, syncId: string) {
  return 'pinler/' + slug + '-' + syncId.slice(0, 8);
}

// A JSON string is a valid YAML double-quoted scalar once the characters JSON leaves as they are, but YAML refuses
// or reads as line breaks, are escaped too: DEL and the C1 controls, the two Unicode separators, and the noncharacters.
const unsafeInYaml = new RegExp('[' + String.fromCharCode(0x7f) + '-' + String.fromCharCode(0x9f)
  + String.fromCharCode(0x2028, 0x2029, 0xfffe, 0xffff) + ']', 'g');

function yamlString(value: string) {
  const json = JSON.stringify(value);
  return json.replace(unsafeInYaml, character => '\\u' + character.charCodeAt(0).toString(16).padStart(4, '0'));
}

function frontMatter(fields: ArticleFileFields) {
  const lines = ['---', 'title: ' + yamlString(fields.title), 'description: ' + yamlString(fields.description),
    'slug: ' + yamlString(fields.slug), 'date: ' + yamlString(fields.date)];
  if (fields.updated) lines.push('updated: ' + yamlString(fields.updated));
  lines.push('lang: ' + yamlString(fields.language));
  if (fields.url) lines.push('canonical_url: ' + yamlString(fields.url));
  if (fields.cover) {
    lines.push('cover: ' + yamlString(fields.cover.url), 'cover_alt: ' + yamlString(fields.cover.alt),
      'cover_credit: ' + yamlString(fields.cover.credit));
  }
  if (fields.tool) lines.push('tool_title: ' + yamlString(fields.tool.title), 'tool_height: ' + fields.tool.height);
  lines.push('---');
  return lines.join('\n');
}

const openingFence = /^ {0,3}(`{3,}|~{3,})(.*)$/;
const closingFence = /^ {0,3}(`{3,}|~{3,})[ \t]*$/;

// MDX reads braces as expressions and < as a component. Outside code they become literal text.
function escapeMdxText(text: string) {
  return text.replace(/[{}<]/g, character => '\\' + character);
}

// Where the run of backticks that closes a code span starts: the next run of exactly the same length.
function closingRun(line: string, from: number, length: number) {
  const runs = /`+/g;
  runs.lastIndex = from;
  for (let run = runs.exec(line); run; run = runs.exec(line)) {
    if (run[0].length === length) return run.index;
  }
  return -1;
}

// Code spans are read the way Markdown reads them, so text between backtick runs of different lengths stays text.
function escapeMdxLine(line: string) {
  let escaped = '';
  let textStart = 0;
  const runs = /`+/g;
  for (let run = runs.exec(line); run; run = runs.exec(line)) {
    const close = closingRun(line, run.index + run[0].length, run[0].length);
    if (close === -1) continue;
    const spanEnd = close + run[0].length;
    escaped += escapeMdxText(line.slice(textStart, run.index)) + line.slice(run.index, spanEnd);
    textStart = spanEnd;
    runs.lastIndex = spanEnd;
  }
  return escaped + escapeMdxText(line.slice(textStart));
}

interface Fence { marker: string; length: number }

// A fence opens with three or more backticks or tildes. A backtick fence's info string holds no backtick.
function fenceOpened(line: string): Fence | null {
  const found = openingFence.exec(line);
  if (!found) return null;
  const run = found[1]!;
  const backtickInInfo = run.startsWith('`') && found[2]!.includes('`');
  if (backtickInInfo) return null;
  return { marker: run[0]!, length: run.length };
}

// It closes on a line of the same character, at least as long, with nothing after it.
function fenceCloses(line: string, open: Fence) {
  const run = closingFence.exec(line)?.[1];
  if (!run) return false;
  const sameMarker = run[0] === open.marker;
  return sameMarker && run.length >= open.length;
}

const moduleLine = /^(?:import|export) /;
const lineEnd = /(\r\n|\n|\r)/;

// MDX reads a line that starts with import or export as a module, wherever a block can start. The first letter as a
// character reference makes it text that reads back as the same word. A space before the word would not last: a site
// that trims the text behind the front matter takes it away.
function moduleLinesAsText(markdown: string) {
  // Lines stand at the even places, with their line ends between them.
  const parts = markdown.split(lineEnd);
  if (!parts.some(part => moduleLine.test(part))) return markdown;
  const inBlocks = mdxLinesInBlocks(markdown);
  return parts.map((part, index) => {
    const startsBlock = moduleLine.test(part) && !inBlocks.has(index / 2 + 1);
    if (!startsBlock) return part;
    return '&#' + part.charCodeAt(0) + ';' + part.slice(1);
  }).join('');
}

function escapeMdx(markdown: string) {
  let open: Fence | null = null;
  return markdown.split('\n').map(line => {
    if (open !== null) {
      if (fenceCloses(line, open)) open = null;
      return line;
    }
    open = fenceOpened(line);
    if (open !== null) return line;
    return escapeMdxLine(line);
  }).join('\n');
}

// A part of the file's body: text of the article, or the mini-tool, which MDX has to read as the component it is.
interface BodyPart { text: string; tool: boolean }

const partBreak = '\n\n';

function joined(parts: BodyPart[]) {
  return parts.map(part => part.text).join(partBreak);
}

const mdxMark = /[{}<]/g;
// The marks that can open code. A brace that closes nothing is text for MDX.
const mdxOpening = /[{<]/g;

function afterBackslash(text: string, index: number) {
  let start = index;
  while (text[start - 1] === '\\') start -= 1;
  return (index - start) % 2 === 1;
}

interface Insertion { at: number; text: string }

// What has to stand before one mark of the article to make it text: nothing when it has its backslash or when MDX reads
// no code there. An address takes in a backslash right behind it, so a space ends the address first.
function neededBefore(text: string, index: number, offset: number, marks: MdxMarks): Insertion | null {
  const escaped = afterBackslash(text, index);
  const behindAddress = marks.endsAddress(offset);
  if (escaped && behindAddress) return { at: index - 1, text: ' ' };
  if (escaped || !marks.reads(offset)) return null;
  if (behindAddress) return { at: index, text: ' \\' };
  return { at: index, text: '\\' };
}

// The insertions each part still needs for the marks a pattern finds.
function missingInsertions(parts: BodyPart[], pattern: RegExp, readMarks = mdxMarks) {
  const found = parts.map(({ text, tool }) => {
    if (tool) return [];
    return [...text.matchAll(pattern)].map(mark => mark.index);
  });
  if (found.every(indexes => indexes.length === 0)) return null;
  const marks = readMarks(joined(parts));
  let start = 0;
  const missing = found.map((indexes, position) => {
    const { text } = parts[position]!;
    const from = start;
    start += text.length + partBreak.length;
    return indexes.map(index => neededBefore(text, index, from + index, marks)).filter(insertion => insertion !== null);
  });
  if (missing.every(insertions => insertions.length === 0)) return null;
  return missing;
}

function withInsertions(parts: BodyPart[], missing: Insertion[][]) {
  return parts.map((part, position) => {
    let text = '';
    let done = 0;
    for (const insertion of missing[position]!) {
      text += part.text.slice(done, insertion.at) + insertion.text;
      done = insertion.at;
    }
    return { ...part, text: text + part.text.slice(done) };
  });
}

// A backslash can turn an address into text, and with it what is code behind it, so the text is read again. The rounds
// are few and nearly always one; what is still bare behind them gets its backslash even in code.
const escapeRounds = 5;

function everyMark(markdown: string): MdxMarks {
  return { ...mdxMarks(markdown), reads: () => true };
}

function escapeAsMdxReads(parts: BodyPart[]) {
  let current = parts;
  for (let round = 0; round < escapeRounds; round += 1) {
    const missing = missingInsertions(current, mdxMark);
    if (missing === null) return current;
    current = withInsertions(current, missing);
  }
  const missing = missingInsertions(current, mdxMark, everyMark);
  if (missing === null) return current;
  return withInsertions(current, missing);
}

// No text of an article may reach MDX as code. The escaping line by line misses code that opens behind the marker of a
// list, code between backticks over several lines, a mark that has its backslash already, and one right behind an
// address. A body in which it left a mark bare is escaped again from the start, the way MDX reads it. Every other file
// keeps the bytes it always had.
function mdxBody(parts: BodyPart[]) {
  let written = parts.map(part => {
    if (part.tool) return part;
    return { ...part, text: escapeMdx(part.text) };
  });
  if (missingInsertions(written, mdxOpening) !== null) written = escapeAsMdxReads(parts);
  // Read as a whole: MDX can take code that opens before the tool to go on behind it.
  return moduleLinesAsText(joined(written));
}

export function mdxSafe(markdown: string) {
  return mdxBody([{ text: markdown, tool: false }]);
}

// A Markdown HTML block ends at the first blank line, so the frame stays on one line: line breaks in its attribute
// values are written as character references, which read back as the same characters.
function markdownToolBlock(tool: ArticleTool) {
  const frame = toolFrame(tool).trimEnd();
  return frame.replaceAll('\r', '&#13;').replaceAll('\n', '&#10;');
}

// MDX reads the frame as JSX: two attributes take their JSX names, and a value other than a plain word goes in as a
// JavaScript string, which keeps quotes, braces and < as text.
const jsxNames = new Map([['srcdoc', 'srcDoc'], ['referrerpolicy', 'referrerPolicy']]);
const plainJsxValue = /^[A-Za-z0-9%-]+$/;

function jsxAttribute([name, value]: ToolFrameAttribute) {
  const jsxName = jsxNames.get(name) ?? name;
  if (typeof value === 'number') return jsxName + '={' + value + '}';
  if (plainJsxValue.test(value)) return jsxName + '="' + value + '"';
  return jsxName + '={' + JSON.stringify(value) + '}';
}

function mdxToolBlock(tool: ArticleTool) {
  const attributes = toolFrameAttributes(tool).map(jsxAttribute);
  return '<figure className="pinler-tool"><iframe ' + attributes.join(' ') + ' /></figure>';
}

function toolBlock(tool: ArticleTool, extension: ArticleExtension) {
  if (extension === 'mdx') return mdxToolBlock(tool);
  return markdownToolBlock(tool);
}

const leadingBlankLines = /^(?:[ \t]*(?:\r\n|\r|\n))+/;

// The tool is a block of its own where the article HTML shows it: after the opening paragraph, or first. The MDX
// escaping runs on the article's text around it, so it never touches the tool.
function partsWithTool(body: string, tool: ArticleTool, extension: ArticleExtension) {
  const offset = toolOffset(body);
  let before = '';
  let after = body;
  if (offset !== -1) {
    before = body.slice(0, offset);
    after = body.slice(offset).replace(leadingBlankLines, '');
  }
  const parts = [{ text: before, tool: false }, { text: toolBlock(tool, extension), tool: true },
    { text: after, tool: false }];
  return parts.filter(part => part.text !== '');
}

function fileBody(markdown: string, tool: ArticleTool | null, extension: ArticleExtension) {
  const trimmed = markdown.trim();
  let parts: BodyPart[] = [{ text: trimmed, tool: false }];
  if (tool) parts = partsWithTool(trimmed, tool, extension);
  if (extension === 'mdx') return mdxBody(parts);
  return joined(parts);
}

export function articleFile(fields: ArticleFileFields, extension: ArticleExtension) {
  return frontMatter(fields) + '\n\n' + fileBody(fields.markdown, fields.tool, extension) + '\n';
}

// The date a file Pinler wrote earlier gave the article, so republishing keeps its place in the site's list.
export function writtenDate(file: string | null) {
  if (!file) return null;
  const block = /^---\n([\s\S]*?)\n---/.exec(file)?.[1];
  if (!block) return null;
  const line = /^date: (".*")$/m.exec(block)?.[1];
  if (!line) return null;
  try {
    const value: unknown = JSON.parse(line);
    if (typeof value !== 'string') return null;
    return value;
  } catch {
    return null;
  }
}

// The id git gives a file's content, so Pinler can tell its own files from files someone changed.
export function gitBlobSha(content: string) {
  const bytes = Buffer.from(content, 'utf8');
  return createHash('sha1').update('blob ' + bytes.length + '\0').update(bytes).digest('hex');
}
