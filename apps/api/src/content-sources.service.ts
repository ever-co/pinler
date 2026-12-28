import { BadRequestException, ConflictException, Inject, Injectable, NotFoundException } from '@nestjs/common';
import { and, eq, inArray, ne, sql } from 'drizzle-orm';
import { youtubeVideoId, youtubeWatchAddress } from '@ever-pinler/providers';
import { firstMention, headlineMaxLength } from './content-rules.js';
import { ContentPlanService } from './content-plan.service.js';
import { ResearchDatabase } from './database.js';
import type { SourcedHeadlineDto } from './dto.js';
import { ResearchService } from './research.service.js';
import { contentHeadlines, type HeadlineSource, type HeadlineSourceKind, type Observation } from './schema.js';

const titleLength = 300;
const publisherLength = 200;
const storyUrl = sql<string>`${contentHeadlines.source}->>'url'`;

interface Story {
  url: string;
  title: string;
  publisher: string | null;
  publishedAt: string | null;
}

export interface NewsOption extends Story {
  // The excluded competitor the publisher, title or address names. Such a story is not offered for an article.
  excludedCompetitor: string | null;
  // The open headline that already reports on this story.
  headlineId: string | null;
}

// A research run an article can be written from, and what a person reads when it does not fit.
interface SourceRun {
  capability: string;
  kind: HeadlineSourceKind;
  read: (observation: Observation) => Story | null;
  unfinished: string;
  missing: string;
  planned: string;
}

function text(value: unknown, limit: number) {
  if (typeof value !== 'string') return null;
  const trimmed = value.trim().replace(/\s+/g, ' ');
  if (!trimmed) return null;
  return trimmed.slice(0, limit);
}

function webAddress(value: unknown) {
  if (typeof value !== 'string' || !URL.canParse(value)) return null;
  const url = new URL(value);
  const web = url.protocol === 'https:' || url.protocol === 'http:';
  if (!web) return null;
  return url.href;
}

function publishedAt(value: unknown) {
  if (typeof value !== 'string') return null;
  if (Number.isNaN(Date.parse(value))) return null;
  return value;
}

// A story as the news search stored it.
function storedStory(observation: Observation): Story | null {
  if (observation.kind !== 'news') return null;
  const url = webAddress(observation.url);
  const title = text(observation.label, titleLength);
  if (!url || !title) return null;
  const details = observation.details ?? {};
  return { url, title, publisher: text(details.publisher, publisherLength), publishedAt: publishedAt(details.publishedAt) };
}

// A video as its reading stored it. Its channel stands where a story names its publisher.
function storedVideo(observation: Observation): Story | null {
  if (observation.kind !== 'video-transcript') return null;
  const url = webAddress(observation.url);
  const title = text(observation.label, titleLength);
  if (!url || !title) return null;
  const details = observation.details ?? {};
  return { url, title, publisher: text(details.channel, publisherLength), publishedAt: null };
}

const newsRun: SourceRun = {
  capability: 'news', kind: 'news', read: storedStory,
  unfinished: 'This news search has not finished yet.',
  missing: 'This news search did not return that story.',
  planned: 'This story is already planned.',
};

const videoRun: SourceRun = {
  capability: 'transcript', kind: 'video', read: storedVideo,
  unfinished: 'Pinler has not finished reading this video.',
  missing: 'This video reading is about another video.',
  planned: 'This video is already planned.',
};

function storiesOf(observations: Observation[], source: SourceRun) {
  const stories: Story[] = [];
  for (const observation of observations) {
    const story = source.read(observation);
    if (story) stories.push(story);
  }
  return stories;
}

// Any address of a video names the same video, so it is compared as its watch address.
function wantedAddress(url: string, source: SourceRun) {
  if (source.kind !== 'video') return url;
  const videoId = youtubeVideoId(url);
  if (!videoId) return url;
  return youtubeWatchAddress(videoId);
}

function excludedBy(story: Story, competitors: string[]) {
  const byPublisher = firstMention(story.publisher ?? '', competitors);
  if (byPublisher) return byPublisher;
  const byTitle = firstMention(story.title, competitors);
  if (byTitle) return byTitle;
  return firstMention(new URL(story.url).hostname, competitors);
}

// A story title can be longer than a headline. It is cut at the last whole word that fits.
function headlineFrom(title: string) {
  if (title.length <= headlineMaxLength) return title;
  const cut = title.slice(0, headlineMaxLength);
  const lastSpace = cut.lastIndexOf(' ');
  if (lastSpace <= 0) return cut;
  return cut.slice(0, lastSpace);
}

function wordsOf(observation: Observation) {
  if (typeof observation.value === 'number') return observation.value;
  return 0;
}

@Injectable()
export class ContentSourcesService {
  constructor(@Inject(ResearchDatabase) private readonly storage: ResearchDatabase,
    @Inject(ContentPlanService) private readonly plan: ContentPlanService,
    @Inject(ResearchService) private readonly research: ResearchService) {}
  private get db() { return this.storage.db; }

  private async finishedRun(tenant: string, projectId: string, runId: string, accepted: SourceRun[], wrongRun: string) {
    const run = await this.research.getRun(tenant, projectId, runId);
    const source = accepted.find(candidate => candidate.capability === run.capability);
    if (!source) throw new BadRequestException(wrongRun);
    if (run.status !== 'completed') throw new ConflictException(source.unfinished);
    const observations: Observation[] = Array.isArray(run.observations) ? run.observations : [];
    return { run, source, observations };
  }

  private async plannedStories(projectId: string, urls: string[]) {
    const planned = new Map<string, string>();
    if (!urls.length) return planned;
    const rows = await this.db.select({ id: contentHeadlines.id, url: storyUrl }).from(contentHeadlines)
      .where(and(eq(contentHeadlines.projectId, projectId), ne(contentHeadlines.state, 'declined'), inArray(storyUrl, urls)));
    for (const row of rows) planned.set(row.url, row.id);
    return planned;
  }

  // The stories a finished news search found, each marked when it is excluded or already planned.
  async options(tenant: string, projectId: string, runId: string) {
    const { excludedCompetitors } = await this.plan.settings(tenant, projectId);
    const { run, observations } = await this.finishedRun(tenant, projectId, runId, [newsRun],
      'This research run is not a news search.');
    const search = observations.find(observation => observation.kind === 'news-search');
    const stories = storiesOf(observations, newsRun);
    const planned = await this.plannedStories(projectId, stories.map(story => story.url));
    const options: NewsOption[] = stories.map(story => ({ ...story,
      excludedCompetitor: excludedBy(story, excludedCompetitors), headlineId: planned.get(story.url) ?? null }));
    return { runId: run.id, query: text(search?.label, titleLength) ?? '', stories: options };
  }

  // The video a finished video reading holds, marked when it is excluded or already planned.
  async transcriptOption(tenant: string, projectId: string, runId: string) {
    const { excludedCompetitors } = await this.plan.settings(tenant, projectId);
    const { run, observations } = await this.finishedRun(tenant, projectId, runId, [videoRun],
      'This research run did not read a video.');
    const reading = observations.find(observation => observation.kind === 'video-transcript');
    const video = reading && storedVideo(reading);
    if (!reading || !video) throw new NotFoundException('This video reading holds no captions.');
    const planned = await this.plannedStories(projectId, [video.url]);
    return { runId: run.id, url: video.url, title: video.title, channel: video.publisher, words: wordsOf(reading),
      truncated: reading.details?.truncated === true, excludedCompetitor: excludedBy(video, excludedCompetitors),
      headlineId: planned.get(video.url) ?? null };
  }

  // Puts a headline in the queue that is written from one story of a news search, or from the video a reading holds.
  async planStory(tenant: string, projectId: string, input: SourcedHeadlineDto) {
    const { excludedCompetitors } = await this.plan.settings(tenant, projectId);
    const { run, source, observations } = await this.finishedRun(tenant, projectId, input.run, [newsRun, videoRun],
      'This research run is not a news search or a video reading.');
    const url = wantedAddress(input.url, source);
    const story = storiesOf(observations, source).find(candidate => candidate.url === url);
    if (!story) throw new NotFoundException(source.missing);
    const excluded = excludedBy(story, excludedCompetitors);
    if (excluded) throw new ConflictException('The content settings exclude "' + excluded + '".');
    const planned = await this.plannedStories(projectId, [story.url]);
    if (planned.has(story.url)) throw new ConflictException(source.planned);
    const headlineSource: HeadlineSource = { kind: source.kind, url: story.url, title: story.title,
      publisher: story.publisher, publishedAt: story.publishedAt, runId: run.id };
    let headline = headlineFrom(story.title);
    if (input.headline !== undefined) headline = input.headline;
    return this.plan.addSourced(tenant, projectId, { headline, brief: input.brief }, headlineSource);
  }
}
