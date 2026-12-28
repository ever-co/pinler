export interface VideoOption {
  videoId: string;
  address: string;
  title: string;
  channel: string | null;
  channelUrl: string | null;
  thumbnail: string;
  length: string | null;
  published: string | null;
  views: number | null;
  excludedCompetitor: string | null;
}
export interface VideoOptions {
  runId: string;
  query: string;
  videos: VideoOption[];
}

export const videoCapability = 'videos';
export const videoQueryMaxLength = 200;
export const endOfArticle = -1;

export function videoOptionsPath(projectId: string, runId: string) {
  return 'projects/' + projectId + '/content/video-options?run=' + encodeURIComponent(runId);
}

export function videoLookupPath(projectId: string, address: string) {
  return 'projects/' + projectId + '/content/video-lookup?url=' + encodeURIComponent(address.trim());
}

export function videoFacts(video: Pick<VideoOption, 'channel' | 'length' | 'views' | 'published'>) {
  const facts: string[] = [];
  if (video.channel) facts.push(video.channel);
  if (video.length) facts.push(video.length);
  if (video.views !== null) facts.push(video.views.toLocaleString('en-US') + ' views');
  if (video.published) facts.push(video.published);
  return facts.join(' · ');
}

// Sites turn a line holding only this link into a player titled with the link text.
export function videoLine(video: Pick<VideoOption, 'title' | 'address'>) {
  const title = video.title.replace(/[\\[\]]/g, match => '\\' + match);
  return '[' + title + '](' + video.address + ')';
}

export function includesVideo(markdown: string, video: Pick<VideoOption, 'videoId'>) {
  return markdown.includes(video.videoId);
}

interface Section {
  heading: string;
  start: number;
  end: number;
}

const fencePattern = /^ {0,3}(```|~~~)/;
const headingPattern = /^ {0,3}(#{1,6})\s+(.+?)\s*#*\s*$/;

// The article's second-level sections, each running until the next heading of the same or a higher level.
function sectionsIn(lines: string[]) {
  const sections: Section[] = [];
  let fence: string | null = null;
  let open: Section | null = null;
  lines.forEach((line, index) => {
    const marker = fencePattern.exec(line)?.[1];
    if (marker && fence === null) {
      fence = marker;
      return;
    }
    if (marker === fence) {
      fence = null;
      return;
    }
    if (fence !== null) return;
    const heading = headingPattern.exec(line);
    if (!heading) return;
    const level = heading[1].length;
    if (level > 2) return;
    if (open) open.end = index;
    open = null;
    if (level < 2) return;
    open = { heading: heading[2], start: index, end: lines.length };
    sections.push(open);
  });
  return sections;
}

export function articleSections(markdown: string) {
  return sectionsIn(markdown.split('\n')).map(section => section.heading);
}

// Puts the line at the end of the chosen section, or at the end of the article, as a paragraph of its own.
export function withVideo(markdown: string, line: string, section: number) {
  const lines = markdown.split('\n');
  const chosen = sectionsIn(lines)[section];
  let at = lines.length;
  if (chosen) at = chosen.end;
  let end = at;
  while (end > 0 && lines[end - 1].trim() === '') end -= 1;
  const after = lines.slice(at);
  const added = ['', line, ''];
  const endsArticle = after.length === 0;
  if (endsArticle && !markdown.endsWith('\n')) added.pop();
  return [...lines.slice(0, end), ...added, ...after].join('\n');
}
