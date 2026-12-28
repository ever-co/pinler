import { isGoogleRedirect, obj, str } from './vendor-utils.js';
import { citationUrl, type Citation, type SourcePassages } from './citations.js';

const referenceIndex = (value: unknown): value is number =>
  typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;

export function searchSurfaceEvidence(
  supplier: 'searchapi' | 'serpapi', textBlocks: unknown, references: unknown, path = '/text_blocks',
) {
  const sources = new Map<number, number | null>();
  const citations = Array.isArray(references) ? references.map((raw, ordinal): Citation => {
    const source = obj(raw);
    if (referenceIndex(source.index)) sources.set(source.index, sources.has(source.index) ? null : ordinal);
    const url = citationUrl(source.link);
    const unresolved = url && isGoogleRedirect(url);
    return { url: unresolved ? undefined : url, title: source.title, excerpt: source.snippet };
  }) : undefined;

  const sourcePassages: SourcePassages = new Map();
  let incomplete = false;
  const childKey = supplier === 'searchapi' ? 'items' : 'list';
  function readBlocks(list: unknown, pointer: string, depth: number): string {
    if (!Array.isArray(list) || !list.length) return '';
    if (depth >= 32) { incomplete = true; return ''; }
    const fragments: string[] = [];
    for (const [index, raw] of list.entries()) {
      const block = obj(raw);
      const blockPath = pointer + '/' + index;
      const table = obj(block.table);
      const cells = [table.headers, ...(Array.isArray(table.rows) ? table.rows : [])]
        .filter(Array.isArray).map(row => row.map(str).filter(Boolean).join(' | '));
      const nested = readBlocks(block[childKey], blockPath + '/' + childKey, depth + 1);
      const text = [str(supplier === 'searchapi' ? block.answer : block.snippet), str(block.code), ...cells, nested]
        .filter(Boolean).join('\n');
      if (text) fragments.push(text);
      if (!Array.isArray(block.reference_indexes)) continue;
      for (const ref of new Set(block.reference_indexes)) {
        if (!referenceIndex(ref) || !sources.has(ref)) { incomplete = true; continue; }
        const ordinal = sources.get(ref);
        // A duplicated reference ID cannot establish which listed URL the block identifies.
        if (ordinal == null || !text.trim()) continue;
        const group = sourcePassages.get(ordinal) ?? { attachment: 'provider-block' as const, count: 0, passages: [] };
        group.count++;
        if (group.passages.length < 3) group.passages.push({ blockPath, referenceIndex: ref, quote: text });
        sourcePassages.set(ordinal, group);
      }
    }
    return fragments.join('\n');
  }
  const text = readBlocks(textBlocks, path, 0);
  return { text, citations, sourcePassages, sourceOrdinals: sources, incomplete };
}
