// SPDX-License-Identifier: Apache-2.0
// Putting a video into an article: what is known about the video, and the line that shows it.
import { inEnglish } from '@ever-pinler/runtime-strings';
import { text } from '../texts/texts.ts';

export interface Video {
  videoId: string;
  address: string;
  title: string;
  channel: string | null;
  length: string | null;
  views: number | null;
  /** In the words of the video site, such as "2 years ago". */
  published: string | null;
}

/** The operation of a supplier that searches videos. */
export const videoSearch = 'videos';

/** How many characters a search for videos takes. */
export const longestVideoSearch = 200;

/** Stands for the end of the article where a section is chosen. */
export const endOfArticle = -1;

export function videoFacts({ channel, length, views, published }: Pick<Video, 'channel' | 'length' | 'views' | 'published'>): string {
  const seen = views === null ? null : text('views', { count: views, views: inEnglish.number(views) });
  return [channel, length, seen, published].filter(Boolean).join(' · ');
}

/** Sites turn a line that holds only this link into a player with the text of the link as its title. */
export function videoLine({ title, address }: Pick<Video, 'title' | 'address'>): string {
  const escaped = title.replace(/[\\[\]]/g, (sign) => `\\${sign}`);
  return `[${escaped}](${address})`;
}

export const hasVideo = (markdown: string, { videoId }: Pick<Video, 'videoId'>): boolean => markdown.includes(videoId);

// ---- The sections of an article

interface Section {
  heading: string;
  /** The line after its last one. */
  end: number;
}

interface Fence {
  sign: string;
  length: number;
}

const fenceLine = /^ {0,3}(`{3,}|~{3,})(.*)$/;
const headingLine = /^ {0,3}(#{1,6})\s+(.+?)\s*#*\s*$/;

/** The block of code a line stands in after it was read, if any. A block ends at a fence of its own kind and length. */
function codeAfter(line: string, open: Fence | undefined): Fence | undefined {
  const [, marks = '', rest = ''] = fenceLine.exec(line) ?? [];
  if (!marks) return open;
  const fence = { sign: marks.charAt(0), length: marks.length };
  const isInline = fence.sign === '`' && rest.includes('`');
  if (!open) return isInline ? undefined : fence;
  const isEnd = fence.sign === open.sign && fence.length >= open.length && rest.trim() === '';
  return isEnd ? undefined : open;
}

/** The sections under a heading of the second level. Each ends at the next heading of its level or above. */
function sectionsOf(lines: readonly string[]): Section[] {
  const sections: Section[] = [];
  let open: Section | undefined;
  let code: Fence | undefined;
  lines.forEach((line, at) => {
    const before = code;
    code = codeAfter(line, before);
    if (before || code) return;
    const [, marks = '', heading = ''] = headingLine.exec(line) ?? [];
    const endsSection = marks.length === 1 || marks.length === 2;
    if (!endsSection) return;
    if (open) open.end = at;
    open = marks.length === 2 ? { heading, end: lines.length } : undefined;
    if (open) sections.push(open);
  });
  return sections;
}

/** The headings a video can go under, in their order. */
export const articleSections = (markdown: string): string[] => sectionsOf(markdown.split('\n')).map(({ heading }) => heading);

/** The article with the line as a paragraph of its own, at the end of the chosen section or of the whole article. */
export function withVideo(markdown: string, line: string, section: number): string {
  const lines = markdown.split('\n');
  const end = sectionsOf(lines)[section]?.end ?? lines.length;
  const before = lines.slice(0, end);
  while (before.at(-1)?.trim() === '') before.pop();
  const after = lines.slice(end);
  const endsWithoutBreak = after.length === 0 && !markdown.endsWith('\n');
  const added = endsWithoutBreak ? ['', line] : ['', line, ''];
  return [...before, ...added, ...after].join('\n');
}
