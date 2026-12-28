import { z } from 'zod';
import { youtubeVideoId, youtubeWatchAddress } from './article-html.js';
import { textField, type Context, type Input, type Observation, type Operation, type Result } from './contracts.js';
import { num, obj, receiptTime, rows, safeLink, searchCountry, str, type Row } from './vendor-utils.js';

export const videoSearchOperation: Operation = {
  metered: true,
  description: 'Find YouTube videos for a search phrase, with their channel, length and thumbnail.',
  fields: [
    textField('query', 'Search phrase', true),
    textField('country', 'Country code (defaults to the project country)'),
  ],
};

type Submit = (params: Record<string, string>) => Promise<{ data: Row; archiveReads: number }>;

const videoQuery = z.string().trim().min(1).max(200);
const lengthPattern = /^\d{1,2}(:\d\d){1,2}$/;

// The thumbnail address is built from the video id, so the page never loads an image address a supplier returned.
export function videoThumbnail(id: string) {
  return 'https://i.ytimg.com/vi/' + id + '/mqdefault.jpg';
}

function videoObservation(row: Row, order: number): Observation | null {
  const id = youtubeVideoId(str(row.link));
  const title = str(row.title).trim();
  if (!id || !title) return null;
  const channel = obj(row.channel);
  let length: string | null = null;
  if (lengthPattern.test(str(row.length))) length = str(row.length);
  return {
    kind: 'video', label: title, value: order, url: youtubeWatchAddress(id),
    details: { videoId: id, channel: str(channel.name).trim() || null, channelUrl: safeLink(channel.link) ?? null,
      length, published: str(row.published_date).trim() || null, views: num(row.views), thumbnail: videoThumbnail(id) },
  };
}

export async function collectVideos(input: Input, ctx: Context, submit: Submit): Promise<Result> {
  const query = videoQuery.parse(input.query);
  const country = searchCountry(input, ctx);
  const params: Record<string, string> = { engine: 'youtube', search_query: query, hl: ctx.language };
  if (country) params.gl = country;
  const { data, archiveReads } = await submit(params);
  const metadata = obj(data.search_metadata);
  if (data.error || str(metadata.status).toLowerCase() !== 'success')
    throw new Error('The search supplier could not complete the video search. Check the connection and allowance.');

  const observations: Observation[] = [];
  for (const row of rows(data.video_results)) {
    const video = videoObservation(row, observations.length + 1);
    if (video) observations.push(video);
  }
  return {
    observations: [{
      kind: 'video-search', label: query, value: observations.length,
      details: { country, language: ctx.language, supplierSearchId: str(metadata.id).trim() || undefined,
        observedAt: receiptTime(metadata), searchSubmissions: 1, archiveReads },
    }, ...observations],
    recommendations: [],
  };
}
