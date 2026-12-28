export interface NewsOption {
  url: string;
  title: string;
  publisher: string | null;
  publishedAt: string | null;
  excludedCompetitor: string | null;
  headlineId: string | null;
}
export interface NewsOptions {
  runId: string;
  query: string;
  stories: NewsOption[];
}

export const newsCapability = 'news';
export const newsQueryMaxLength = 200;

export function newsOptionsPath(projectId: string, runId: string) {
  return 'projects/' + projectId + '/content/news-options?run=' + encodeURIComponent(runId);
}

export function sourcedHeadlinesPath(projectId: string) {
  return 'projects/' + projectId + '/content/sourced-headlines';
}

// The search runs on the first topic the site covers, or on the project name when no topic is set.
export function defaultNewsQuery(cover: string[], projectName: string) {
  const topic = cover.find(item => item.trim());
  if (topic) return topic.trim();
  return projectName;
}

function storyDay(value: string | null) {
  if (!value) return null;
  const time = new Date(value);
  if (Number.isNaN(time.getTime())) return null;
  return new Intl.DateTimeFormat('en-US', { dateStyle: 'medium', timeZone: 'UTC' }).format(time);
}

// The publisher and the day the story came out, as far as the search knows them.
export function storyFacts(story: Pick<NewsOption, 'publisher' | 'publishedAt'>) {
  const facts: string[] = [];
  if (story.publisher) facts.push(story.publisher);
  const day = storyDay(story.publishedAt);
  if (day) facts.push(day);
  return facts.join(' · ');
}

// Why a story cannot be planned, or null when it can.
export function storyRefusal(story: Pick<NewsOption, 'excludedCompetitor' | 'headlineId'>) {
  if (story.excludedCompetitor) return 'From or about ' + story.excludedCompetitor + ', which the content settings exclude.';
  if (story.headlineId) return 'Already in the writing queue.';
  return null;
}
