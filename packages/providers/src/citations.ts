import { fromMarkdown } from 'mdast-util-from-markdown';
import { matchesHost, textField } from './contracts.js';
import { obj, safeLink, str } from './vendor-utils.js';

export const comparisonField = textField('comparisonDomains', 'Competing domains (comma-separated)');
export interface Citation {
  url?: unknown;
  title?: unknown;
  excerpt?: unknown;
  start?: unknown;
  end?: unknown;
}
export type SourcePassages = Map<number, {
  attachment: 'provider-block' | 'provider-marker';
  count: number;
  passages: ({ blockPath: string; referenceIndex: number; quote: string } |
    { start: number; end: number; referenceNumber: number; quote: string })[];
}>;
interface Span {
  start: number;
  end: number;
  label?: string;
}
type Tree = ReturnType<typeof fromMarkdown>;
type Node = Tree | Tree['children'][number];
const unsafe = /[\p{Cc}\p{Bidi_Control}]/u;

export function citationUrl(value: unknown) {
  return typeof value === 'string' &&
    /^https?:\/\//iu.test(value) &&
    value.length <= 8192 &&
    !unsafe.test(value)
    ? safeLink(value)
    : undefined;
}
function displayText(value: unknown, max: number) {
  return str(value)
    .replace(/[\p{Cc}\p{Bidi_Control}]/gu, ' ')
    .replace(/\s+/gu, ' ')
    .trim()
    .slice(0, max)
    .replace(/[\ud800-\udbff]$/u, '');
}
function comparisonHosts(value: unknown) {
  const values = typeof value === 'string' ? value.split(/[\s,]+/) : Array.isArray(value) ? value : [];
  return [
    ...new Set(
      values.slice(0, 100).flatMap((v) => {
        if (typeof v !== 'string' || !v) return [];
        const url = /^https?:\/\//iu.test(v)
          ? citationUrl(v)
          : /[/?#@:]/u.test(v)
            ? undefined
            : citationUrl('https://' + v);
        return url ? [new URL(url).hostname.replace(/\.$/u, '')] : [];
      }),
    ),
  ].sort((a, b) => b.length - a.length);
}
function validSpan(text: string, start: unknown, end: unknown): Span | undefined {
  if (
    typeof start !== 'number' ||
    typeof end !== 'number' ||
    !Number.isSafeInteger(start) ||
    !Number.isSafeInteger(end) ||
    start < 0 ||
    end <= start ||
    end > text.length
  )
    return;
  if (
    /[\udc00-\udfff]/u.test(text.charAt(start)) ||
    /[\udc00-\udfff]/u.test(text.charAt(end)) ||
    !text.slice(start, end).trim()
  )
    return;
  return { start, end };
}

// Offsets in supplier annotations are local to their own text block. Convert before joining blocks.
export function joinAnnotatedAnswer(
  parts: { text: string; annotations: unknown }[],
  separator: string,
  supplier: 'xai' | 'data',
) {
  let answer = '';
  const citations: Citation[] = [];
  let known = false,
    incomplete = false;
  for (const part of parts) {
    if (answer && part.text) answer += separator;
    const base = answer.length;
    answer += part.text;
    if (!Array.isArray(part.annotations)) {
      if (part.text) incomplete = true;
      continue;
    }
    known = true;
    const blockLinks = supplier === 'xai' ? markdownLinks(part.text) : undefined;
    const points = [0];
    if (supplier === 'xai')
      for (const char of part.text) points.push(points[points.length - 1]! + char.length);
    for (const item of part.annotations) {
      const a = obj(item);
      if (supplier === 'xai' && a.type && a.type !== 'url_citation') continue;
      const start =
        supplier === 'xai' && typeof a.start_index === 'number' ? points[a.start_index] : a.start_index;
      const end = supplier === 'xai' && typeof a.end_index === 'number' ? points[a.end_index] : a.end_index;
      const span = validSpan(part.text, start, end);
      // The data API does not specify its Unicode indexing unit. With astral text, require corroboration.
      const url = citationUrl(a.url);
      const reliable =
        span &&
        (supplier === 'xai'
          ? url && blockLinks?.get(url)?.some((l) => l.start === span.start && l.end === span.end)
          : !/[\u{10000}-\u{10ffff}]/u.test(part.text) || part.text.slice(span.start, span.end) === a.text);
      citations.push({
        url: a.url,
        title: a.title,
        excerpt: a.text,
        ...(reliable ? { start: base + span.start, end: base + span.end } : {}),
      });
    }
  }
  return { answer, citations: known ? citations : undefined, incomplete: known && incomplete };
}

function markdownLinks(answer: string) {
  const matches = new Map<string, Span[]>();
  const definitions = new Map<string, string>();
  const links: Extract<Node, { type: 'link' | 'linkReference' }>[] = [];
  // Sources without Markdown syntax need no parse. Code spans and fenced code are not links in the syntax tree.
  if (!answer.includes('[')) return matches;
  try {
    const stack: Node[] = [fromMarkdown(answer)];
    while (stack.length) {
      const n = stack.pop()!;
      if (n.type === 'definition' && !definitions.has(n.identifier)) definitions.set(n.identifier, n.url);
      else if (n.type === 'link' || n.type === 'linkReference') links.push(n);
      if ('children' in n) for (let i = n.children.length - 1; i >= 0; i--) stack.push(n.children[i]!);
    }
    for (const n of links) {
      const url = citationUrl(n.type === 'link' ? n.url : definitions.get(n.identifier));
      const start = n.position?.start.offset,
        end = n.position?.end.offset;
      if (!url || start === undefined || end === undefined || answer[start] !== '[') continue;
      const spans = matches.get(url) ?? [];
      const words: string[] = [];
      const children: Node[] = [...n.children].reverse();
      while (children.length) {
        const child = children.pop()!;
        if (child.type === 'text' || child.type === 'inlineCode') words.push(child.value);
        else if ('children' in child)
          for (let i = child.children.length - 1; i >= 0; i--) children.push(child.children[i]!);
      }
      spans.push({ start, end, label: words.join('') });
      matches.set(url, spans);
    }
  } catch {
    // A parser limit on a deeply nested capture must not discard its supplied source list.
  }
  return matches;
}
function passage(answer: string, span: Span) {
  const left = Math.max(0, span.start - 140, answer.lastIndexOf('\n', span.start - 1) + 1);
  const nextLine = answer.indexOf('\n', span.end);
  const right = Math.min(answer.length, span.end + 90, nextLine === -1 ? answer.length : nextLine);
  const anchor = span.label ?? answer.slice(span.start, span.end);
  const excerpt = displayText(anchor, 160);
  return {
    start: span.start,
    end: span.end,
    quote: displayText(
      answer.slice(left, span.start) +
        excerpt +
        (anchor.length > 160 ? '…' : '') +
        answer.slice(span.end, right),
      410,
    ),
  };
}
// This notation is interpreted only for a supplier that defines it in its response contract.
export function numberedSourcePassages(answer: string, sourceCount: number) {
  const sourcePassages: SourcePassages = new Map();
  let incomplete = false;
  if (!answer.includes('[[')) return { sourcePassages, incomplete };
  let root: Tree;
  try { root = fromMarkdown(answer); } catch { return { sourcePassages, incomplete: true }; }
  const nodes: Node[] = [root];
  while (nodes.length) {
    const node = nodes.pop()!;
    if (node.type === 'text') {
      const from = node.position?.start.offset, to = node.position?.end.offset;
      if (from === undefined || to === undefined) continue;
      for (const marker of answer.slice(from, to).matchAll(/\[\[(\d+(?:[ \t]*,[ \t]*\d+)*)\]\]/gu)) {
        const start: number = from + marker.index;
        const end = start + marker[0].length;
        let escapeStart = start;
        while (escapeStart > 0 && answer[escapeStart - 1] === '\\') escapeStart--;
        if ((start - escapeStart) % 2 || answer[start - 1] === '[' || answer[end] === ']') continue;
        for (const number of new Set(marker[1]!.split(',').map(Number))) {
          if (!Number.isSafeInteger(number) || number < 1 || number > sourceCount) {
            incomplete = true;
            continue;
          }
          const group = sourcePassages.get(number - 1) ?? { attachment: 'provider-marker' as const, count: 0, passages: [] };
          group.count++;
          if (group.passages.length < 3)
            group.passages.push({ ...passage(answer, { start, end }), referenceNumber: number });
          sourcePassages.set(number - 1, group);
        }
      }
    } else if ('children' in node && node.type !== 'link' && node.type !== 'linkReference') {
      if (node.type === 'paragraph' && node.children.some(child => child.type === 'html')) continue;
      for (let i = node.children.length - 1; i >= 0; i--) nodes.push(node.children[i]!);
    }
  }
  return { sourcePassages, incomplete };
}
export function explainCitations(
  answer: string,
  project: string,
  comparison: unknown,
  citations: Citation[],
  sourcePassages?: SourcePassages,
) {
  const links = citations.length ? markdownLinks(answer) : new Map<string, Span[]>();
  const peers = comparisonHosts(comparison);
  const observed = [];
  for (const [index, citation] of citations.entries()) {
    const url = citationUrl(citation.url);
    if (!url) continue;
    const host = new URL(url).hostname.replace(/\.$/u, '');
    const owned = matchesHost(host, project.replace(/\.$/u, ''));
    const peer = peers.find((domain) => matchesHost(host, domain));
    const relationship = owned ? 'project' : peer ? 'competing' : 'unclassified';
    const span = validSpan(answer, citation.start, citation.end);
    const matchingLinks = links.get(url) ?? [];
    const spans = span
      ? [matchingLinks.find((link) => link.start === span.start && link.end === span.end) ?? span]
      : matchingLinks;
    const recorded = sourcePassages?.get(index);
    observed.push({
      url,
      title: displayText(citation.title, 300) || host,
      excerpt: displayText(citation.excerpt, 1200),
      owned,
      relationship,
      matchedDomain: owned ? project : peer,
      attachment: span ? 'provider-span' : recorded?.attachment ?? (spans.length ? 'markdown-link' : 'source-list'),
      passages: recorded && !span ? recorded.passages.map(p => ({ ...p, quote: displayText(p.quote, 410) }))
        : spans.slice(0, 3).map((range) => passage(answer, range)),
      passageCount: recorded && !span ? recorded.count : spans.length,
      start: span?.start, end: span?.end,
    });
  }
  return observed;
}
