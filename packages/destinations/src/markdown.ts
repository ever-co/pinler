export interface Section {
  heading: string;
  level: number;
  line: number;
  items: number;
}
export interface Insertion {
  content: string;
  line: number;
  text: string;
  before: string | null;
  after: string | null;
  section: string | null;
}
interface Item {
  index: number;
  end: number;
  indent: string;
  bullet: string;
  key: string;
}
interface Heading {
  index: number;
  level: number;
  text: string;
}

const headingPattern = /^(#{1,6})\s+(.*?)\s*#*\s*$/;
const itemPattern = /^(\s*)([-*+])\s+(.*)$/;
const fencePattern = /^\s*(`{3,}|~{3,})(.*)$/;

export function normalizeHeading(value: string) {
  const linkText = value.replace(/\[([^\]]*)\]\([^)]*\)/g, '$1');
  return linkText.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim();
}

function itemKey(content: string) {
  const link = /^\s*(?:\*\*)?\[([^\]]+)\]/.exec(content);
  const label = link ? link[1]! : content.split(/\s[-–—:]\s/)[0]!;
  return label.replace(/[*_`]/g, '').trim().toLowerCase();
}

interface Fence {
  marker: string;
  length: number;
}

// A fence closes only with the same character, at least as many of them, and nothing after.
function nextFence(open: Fence | null, line: string): Fence | null {
  const match = fencePattern.exec(line);
  if (!match) return open;
  const run = match[1]!;
  if (!open) return { marker: run[0]!, length: run.length };
  const closes = run[0] === open.marker && run.length >= open.length && match[2]!.trim() === '';
  if (closes) return null;
  return open;
}

function indentOf(line: string) {
  return line.length - line.trimStart().length;
}

function parse(markdown: string) {
  const eol = markdown.includes('\r\n') ? '\r\n' : '\n';
  const lines = markdown.split(/\r?\n/);
  const headings: Heading[] = [];
  const code = codeLines(lines, 0, lines.length);
  lines.forEach((line, index) => {
    if (code.has(index)) return;
    const match = headingPattern.exec(line);
    if (match) headings.push({ index, level: match[1]!.length, text: match[2]! });
  });
  return { eol, lines, headings };
}

function regionEnd(lines: string[], headings: Heading[], start: number) {
  const next = headings.find(heading => heading.index > start);
  return next ? next.index : lines.length;
}

// Lines inside a fenced code block, the fences included.
function codeLines(lines: string[], from: number, to: number) {
  const code = new Set<number>();
  let fence: Fence | null = null;
  for (let index = from; index < to; index++) {
    const inCode = fence !== null;
    fence = nextFence(fence, lines[index]!);
    if (inCode || fence) code.add(index);
  }
  return code;
}

function itemAt(lines: string[], code: Set<number>, index: number) {
  if (code.has(index)) return null;
  return itemPattern.exec(lines[index]!);
}

// Top-level items of one region. A nested line, a wrapped continuation or an indented paragraph after a blank
// line belongs to the item above it.
function items(lines: string[], from: number, to: number): Item[] {
  const found: Item[] = [];
  const code = codeLines(lines, from, to);
  let minimum: number | null = null;
  for (let index = from; index < to; index++) {
    const match = itemAt(lines, code, index);
    if (match && (minimum === null || match[1]!.length < minimum)) minimum = match[1]!.length;
  }
  if (minimum === null) return found;
  let open = false;
  for (let index = from; index < to; index++) {
    const line = lines[index]!;
    const match = itemAt(lines, code, index);
    const topLevel = match !== null && match[1]!.length === minimum;
    if (topLevel) {
      found.push({ index, end: index, indent: match[1]!, bullet: match[2]!, key: itemKey(match[3]!) });
      open = true;
      continue;
    }
    const last = found.at(-1);
    if (!last || !open || line.trim() === '') continue;
    const adjacent = last.end === index - 1;
    const indented = indentOf(line) > minimum;
    const continues = !headingPattern.test(line) && (adjacent || indented);
    if (continues) last.end = index;
    else open = false;
  }
  return found;
}

export function listSections(markdown: string): Section[] {
  const { lines, headings } = parse(markdown);
  return headings.map(heading => ({
    heading: heading.text,
    level: heading.level,
    line: heading.index + 1,
    items: items(lines, heading.index + 1, regionEnd(lines, headings, heading.index)).length,
  })).filter(section => section.items > 0);
}

export function insertEntry(markdown: string, entry: string, options: {
  section: string | null;
  ordering: 'alphabetical' | 'append';
  sortKey: string;
}): Insertion {
  const { eol, lines, headings } = parse(markdown);
  let from = 0;
  let to = lines.length;
  let section: Heading | undefined;
  if (options.section !== null) {
    const wanted = normalizeHeading(options.section);
    section = headings.find(heading => normalizeHeading(heading.text) === wanted);
    if (!section) throw new Error('The list has no section named "' + options.section + '".');
    from = section.index + 1;
    to = regionEnd(lines, headings, section.index);
  }
  const existing = items(lines, from, to);
  // One new line next to existing entries keeps the list intact. An empty section would need blank lines around it.
  if (!existing.length) {
    const where = section ? 'The section "' + section.text + '"' : 'The list';
    throw new Error(where + ' has no entries yet. Choose a section that already lists products.');
  }
  const reference = existing[0]!;
  const text = reference.indent + reference.bullet + ' ' + entry;
  const key = options.sortKey.toLowerCase();
  const later = options.ordering === 'alphabetical'
    ? existing.find(item => item.key.localeCompare(key, 'en', { sensitivity: 'base' }) > 0)
    : undefined;
  const at = later ? later.index : existing.at(-1)!.end + 1;
  const before = at > 0 ? lines[at - 1]! : null;
  const after = at < lines.length ? lines[at]! : null;
  lines.splice(at, 0, text);
  return { content: lines.join(eol), line: at + 1, text, before, after, section: section?.text ?? null };
}

function normalizedUrl(value: string) {
  return value.trim().toLowerCase().replace(/^https?:\/\//, '').replace(/^www\./, '').replace(/\.git$/, '').replace(/\/+$/, '');
}

// Lines that already carry the product, by its repository, its website or its exact name.
export function findExisting(markdown: string, product: { name: string; repositoryUrl: string | null; websiteUrl: string | null }) {
  const needles = [product.repositoryUrl, product.websiteUrl].filter((value): value is string => Boolean(value))
    .map(normalizedUrl).filter(value => value.includes('/') || value.includes('.'));
  const name = product.name.trim().toLowerCase();
  const matches: { line: number; text: string }[] = [];
  markdown.split(/\r?\n/).forEach((line, index) => {
    const lower = line.toLowerCase();
    const urlMatch = needles.some(needle => {
      const position = lower.indexOf(needle);
      if (position < 0) return false;
      const next = lower[position + needle.length];
      return next === undefined || !/[a-z0-9._-]/.test(next) || (next === '.' && lower.startsWith('.git', position + needle.length));
    });
    const nameMatch = lower.includes('[' + name + ']');
    if (urlMatch || nameMatch) matches.push({ line: index + 1, text: line });
  });
  return matches;
}
