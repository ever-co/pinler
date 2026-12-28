import { BadRequestException, ConflictException, Inject, Injectable, ServiceUnavailableException } from '@nestjs/common';
import { readVideo, VideoLookupError, videoThumbnail, youtubeVideoId, youtubeWatchAddress,
  type VideoDetails } from '@ever-pinler/providers';
import { firstMention } from './content-rules.js';
import { ContentPlanService } from './content-plan.service.js';
import { ResearchService } from './research.service.js';

const addressLength = 2000;
const titleLength = 300;
const lengthPattern = /^\d{1,2}(:\d\d){1,2}$/;

export interface VideoOption extends VideoDetails {
  length: string | null;
  published: string | null;
  views: number | null;
  // The excluded competitor the channel or title names. Such a video is not offered for the article.
  excludedCompetitor: string | null;
}

function lookupFailure(error: unknown) {
  if (!(error instanceof VideoLookupError)) return error;
  if (error.unavailable) return new ServiceUnavailableException(error.message);
  return new BadRequestException(error.message);
}

function text(value: unknown, limit: number) {
  if (typeof value !== 'string') return null;
  const trimmed = value.trim();
  if (!trimmed) return null;
  return trimmed.slice(0, limit);
}

function excludedBy(video: { title: string; channel: string | null }, competitors: string[]) {
  const byChannel = firstMention(video.channel ?? '', competitors);
  if (byChannel) return byChannel;
  return firstMention(video.title, competitors);
}

// A search result as a provider stored it. The address and thumbnail are rebuilt from the video id.
function storedVideo(observation: { label: unknown; details?: Record<string, unknown> | null }) {
  const details = observation.details ?? {};
  const videoId = youtubeVideoId(youtubeWatchAddress(String(details.videoId ?? '')));
  const title = text(observation.label, titleLength);
  if (!videoId || !title) return null;
  let length: string | null = null;
  if (typeof details.length === 'string' && lengthPattern.test(details.length)) length = details.length;
  let views: number | null = null;
  if (typeof details.views === 'number' && Number.isSafeInteger(details.views)) views = details.views;
  let channelUrl: string | null = null;
  if (typeof details.channelUrl === 'string' && URL.canParse(details.channelUrl)) channelUrl = details.channelUrl;
  return { videoId, address: youtubeWatchAddress(videoId), title, channel: text(details.channel, titleLength), channelUrl,
    thumbnail: videoThumbnail(videoId), length, published: text(details.published, 40), views };
}

@Injectable()
export class ContentVideosService {
  constructor(@Inject(ContentPlanService) private readonly plan: ContentPlanService,
    @Inject(ResearchService) private readonly research: ResearchService) {}

  // The videos a finished video search found, each marked when it comes from an excluded competitor.
  async options(tenant: string, projectId: string, runId: string) {
    const { excludedCompetitors } = await this.plan.settings(tenant, projectId);
    const run = await this.research.getRun(tenant, projectId, runId);
    if (run.capability !== 'videos') throw new BadRequestException('This research run is not a video search.');
    if (run.status !== 'completed') throw new ConflictException('This video search has not finished yet.');
    const observations = Array.isArray(run.observations) ? run.observations : [];
    const search = observations.find(observation => observation.kind === 'video-search');
    const videos: VideoOption[] = [];
    for (const observation of observations) {
      if (observation.kind !== 'video') continue;
      const video = storedVideo(observation);
      if (video) videos.push({ ...video, excludedCompetitor: excludedBy(video, excludedCompetitors) });
    }
    return { runId: run.id, query: text(search?.label, titleLength) ?? '', videos };
  }

  // A pasted address, read from YouTube for its title and channel.
  async lookup(tenant: string, projectId: string, address: string | undefined): Promise<VideoOption> {
    const { excludedCompetitors } = await this.plan.settings(tenant, projectId);
    const pasted = address?.trim() ?? '';
    if (!pasted) throw new BadRequestException('Paste the address of a YouTube video.');
    if (pasted.length > addressLength) throw new BadRequestException('A video address has ' + addressLength + ' characters at most.');
    let video: VideoDetails;
    try {
      video = await readVideo(pasted);
    } catch (error) {
      throw lookupFailure(error);
    }
    return { ...video, length: null, published: null, views: null, excludedCompetitor: excludedBy(video, excludedCompetitors) };
  }
}
