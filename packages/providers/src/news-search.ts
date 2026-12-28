import { z } from 'zod';
import { textField, type Context, type Input, type Observation, type Operation, type Result } from './contracts.js';
import { obj, receiptTime, rows, safeLink, searchCountry, str, type Row } from './vendor-utils.js';

const newsOrders = ['most relevant', 'newest first'] as const;

export const newsSearchOperation: Operation = {
  metered: true,
  description: 'Find news stories for a search phrase, with their publisher and date.',
  fields: [
    textField('query', 'Search phrase', true),
    { name: 'order', label: 'Order', type: 'select', options: [...newsOrders] },
    textField('country', 'Country code (defaults to the project country)'),
  ],
};

type Submit = (params: Record<string, string>) => Promise<{ data: Row; archiveReads: number }>;

const newsQuery = z.string().trim().min(1).max(200);
const newsOrder = z.enum(newsOrders).default('most relevant');
const storyLimit = 20;

// A news result is a story, or a cluster that holds a highlighted story and more stories on the same event.
function storyRows(data: Row) {
  const stories: Row[] = [];
  for (const row of rows(data.news_results)) {
    stories.push(row);
    stories.push(obj(row.highlight));
    stories.push(...rows(row.stories));
  }
  return stories;
}

function storyObservation(row: Row, order: number): Observation | null {
  const link = safeLink(row.link);
  const title = str(row.title).trim();
  if (!link || !title) return null;
  const published = z.iso.datetime({ offset: true }).safeParse(str(row.iso_date));
  let publishedAt: string | null = null;
  if (published.success) publishedAt = published.data;
  const source = obj(row.source);
  return {
    kind: 'news', label: title, value: order, url: link,
    details: { publisher: str(source.name).trim() || null, publishedAt },
  };
}

export async function collectNews(input: Input, ctx: Context, submit: Submit): Promise<Result> {
  const query = newsQuery.parse(input.query);
  const order = newsOrder.parse(input.order || undefined);
  const country = searchCountry(input, ctx);
  const params: Record<string, string> = { engine: 'google_news', q: query, hl: ctx.language };
  if (country) params.gl = country;
  if (order === 'newest first') params.so = '1';
  const { data, archiveReads } = await submit(params);
  const metadata = obj(data.search_metadata);
  if (data.error || str(metadata.status).toLowerCase() !== 'success')
    throw new Error('The search supplier could not complete the news search. Check the connection and allowance.');

  const seen = new Set<string>();
  const observations: Observation[] = [];
  for (const row of storyRows(data)) {
    if (observations.length === storyLimit) break;
    const story = storyObservation(row, observations.length + 1);
    const address = story?.url;
    if (!story || !address || seen.has(address)) continue;
    seen.add(address);
    observations.push(story);
  }
  return {
    observations: [{
      kind: 'news-search', label: query, value: observations.length,
      details: { country, language: ctx.language, order, supplierSearchId: str(metadata.id).trim() || undefined,
        observedAt: receiptTime(metadata), searchSubmissions: 1, archiveReads },
    }, ...observations],
    recommendations: [],
  };
}
