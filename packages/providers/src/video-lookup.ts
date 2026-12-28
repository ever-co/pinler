import { youtubeVideoId, youtubeWatchAddress } from './article-html.js';
import { userAgent } from './outbound.js';
import { videoThumbnail } from './video-search.js';
import { obj, safeLink, str } from './vendor-utils.js';

export const youtubeOembed = 'https://www.youtube.com/oembed';
const requestTimeout = 15_000;
const titleLength = 300;

export interface VideoDetails {
  videoId: string;
  address: string;
  title: string;
  channel: string | null;
  channelUrl: string | null;
  thumbnail: string;
}

export interface VideoLookupOptions {
  signal?: AbortSignal;
}

// Unavailable when YouTube could not be reached; otherwise the video itself was refused.
export class VideoLookupError extends Error {
  constructor(message: string, readonly unavailable = false) {
    super(message);
    this.name = 'VideoLookupError';
  }
}

function refusal(status: number) {
  const withheld = status === 401 || status === 403;
  if (withheld) return new VideoLookupError('The owner of this video does not let other sites show it. Choose another video.');
  const missing = status === 400 || status === 404;
  if (missing) return new VideoLookupError('YouTube has no public video at this address. Check it, or choose another video.');
  return new VideoLookupError('YouTube answered HTTP ' + status + '. Try again later.', true);
}

function withTimeout(signal?: AbortSignal) {
  const timeout = AbortSignal.timeout(requestTimeout);
  if (!signal) return timeout;
  return AbortSignal.any([signal, timeout]);
}

// The title and channel of a YouTube video, read from YouTube's public oEmbed answer, which needs no key.
export async function readVideo(address: string, options: VideoLookupOptions = {}): Promise<VideoDetails> {
  const videoId = youtubeVideoId(address.trim());
  if (!videoId) throw new VideoLookupError('Paste the address of a YouTube video, such as https://www.youtube.com/watch?v=...');
  const watch = youtubeWatchAddress(videoId);
  const request = new URL(youtubeOembed);
  request.searchParams.set('url', watch);
  request.searchParams.set('format', 'json');
  let response: Response;
  try {
    response = await fetch(request, { headers: { 'user-agent': userAgent, accept: 'application/json' }, redirect: 'error',
      signal: withTimeout(options.signal) });
  } catch {
    throw new VideoLookupError('YouTube did not answer. Try again in a minute.', true);
  }
  if (!response.ok) {
    await response.body?.cancel();
    throw refusal(response.status);
  }
  const answer = obj(await response.json());
  const title = str(answer.title).trim().slice(0, titleLength);
  if (!title) throw new VideoLookupError('YouTube has no public video at this address. Check it, or choose another video.');
  return { videoId, address: watch, title, channel: str(answer.author_name).trim() || null,
    channelUrl: safeLink(answer.author_url) ?? null, thumbnail: videoThumbnail(videoId) };
}
