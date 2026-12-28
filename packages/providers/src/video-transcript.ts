import { z } from 'zod';
import { youtubeVideoId, youtubeWatchAddress } from './article-html.js';
import { textField, type Context, type Input, type Operation, type Result } from './contracts.js';
import { obj, receiptTime, rows, str, type Row } from './vendor-utils.js';
import { readVideo, type VideoDetails } from './video-lookup.js';

export const transcriptTextLimit = 15_000;

export const videoTranscriptOperation: Operation = {
  metered: true,
  description: 'Read what a YouTube video says from its captions, with its title and channel.',
  fields: [
    textField('video', 'YouTube video address', true),
    textField('language', 'Caption language code (defaults to the project language)'),
  ],
};

type Submit = (params: Record<string, string>) => Promise<{ data: Row; archiveReads: number }>;
type Lookup = (address: string) => Promise<VideoDetails>;

const languageCode = z.string().trim().regex(/^[a-z]{2,3}(-[a-z0-9]{2,8})*$/i);

interface Chapter { title: string; startMs: number }
interface Part { heading: string | null; snippets: string[] }

function startOf(row: Row) {
  const value = Number(row.start_ms);
  if (Number.isFinite(value)) return value;
  return 0;
}

function chaptersOf(data: Row): Chapter[] {
  const chapters: Chapter[] = [];
  for (const row of rows(data.chapters)) {
    const title = str(row.chapter).replace(/\s+/g, ' ').trim();
    if (title) chapters.push({ title, startMs: startOf(row) });
  }
  return chapters.sort((first, second) => first.startMs - second.startMs);
}

function block(part: Part) {
  const said = part.snippets.join(' ');
  if (!part.heading) return said;
  return part.heading + '\n' + said;
}

// Cut on the last whole word that fits, so the writer never reads half a word.
function cut(text: string) {
  if (text.length <= transcriptTextLimit) return { text, truncated: false };
  const kept = text.slice(0, transcriptTextLimit);
  const lastSpace = kept.lastIndexOf(' ');
  if (lastSpace <= 0) return { text: kept, truncated: true };
  return { text: kept.slice(0, lastSpace), truncated: true };
}

// What the video says, one block per chapter when it has chapters, each opened by the chapter's title.
export function transcriptText(data: Row) {
  const chapters = chaptersOf(data);
  const parts: Part[] = [{ heading: null, snippets: [] }];
  let next = 0;
  for (const row of rows(data.transcript)) {
    const snippet = str(row.snippet).replace(/\s+/g, ' ').trim();
    if (!snippet) continue;
    const start = startOf(row);
    while (next < chapters.length && chapters[next]!.startMs <= start) {
      parts.push({ heading: chapters[next]!.title, snippets: [] });
      next += 1;
    }
    parts.at(-1)!.snippets.push(snippet);
  }
  const blocks = parts.filter(part => part.snippets.length).map(block);
  return cut(blocks.join('\n\n'));
}

function wordCount(text: string) {
  if (!text) return 0;
  return text.split(/\s+/).length;
}

// The video is looked up first, so a video its owner keeps off other sites is refused before the metered read.
export async function collectTranscript(input: Input, ctx: Context, submit: Submit,
  lookup: Lookup = readVideo): Promise<Result> {
  const videoId = youtubeVideoId(str(input.video).trim());
  if (!videoId) throw new Error('Paste the address of a YouTube video, such as https://www.youtube.com/watch?v=...');
  const language = languageCode.parse(input.language || ctx.language);
  const video = await lookup(youtubeWatchAddress(videoId));
  const { data, archiveReads } = await submit({ engine: 'youtube_video_transcript', v: videoId, language_code: language });
  const metadata = obj(data.search_metadata);
  if (data.error) throw new Error('The search supplier found no captions for this video. Choose a video with captions.');
  if (str(metadata.status).toLowerCase() !== 'success')
    throw new Error('The search supplier could not read this video. Check the connection and allowance.');
  const { text, truncated } = transcriptText(data);
  if (!text) throw new Error('This video has no captions Pinler can read. Choose a video with captions.');
  return {
    observations: [{
      kind: 'video-transcript', label: video.title, value: wordCount(text), url: video.address,
      details: { videoId, channel: video.channel, channelUrl: video.channelUrl, language, text, truncated,
        supplierSearchId: str(metadata.id).trim() || undefined, observedAt: receiptTime(metadata), searchSubmissions: 1,
        archiveReads },
    }],
    recommendations: [],
  };
}
