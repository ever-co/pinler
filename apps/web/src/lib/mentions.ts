import type { Field, Provider } from './models';

export const mentionLimits = { questions: 50, questionLength: 300, competitors: 10 };

export interface QuestionRoute {
  watchId: string;
  providerId: string;
  engine: unknown;
  model: unknown;
  scheduleId: string | null;
  intervalMinutes: number | null;
  enabled: boolean | null;
  nextRunAt: string | null;
}

export interface BuyerQuestions {
  revision: number;
  competitors: string[];
  questions: { question: string; routes: QuestionRoute[] }[];
  updatedAt: string | null;
}

export interface SavedBuyerQuestions extends BuyerQuestions {
  paused: number;
}

export interface QuestionSuggestion {
  question: string;
  source: 'keyword' | 'category' | 'competitor';
  basis: string;
  runId: string | null;
  volume: number | null;
}

export interface QuestionSuggestions {
  suggestions: QuestionSuggestion[];
  sources: { keywordRuns: number; categories: number; competitors: number };
}

export interface TrackedQuestion {
  question: string;
  watchId: string;
  scheduleId: string;
}

export interface TrackingPreview {
  providerId: string;
  revision: number;
  questions: number;
  toTrack: number;
  toUpdate: number;
  alreadyTracked: number;
  intervalMinutes: number;
  runsPer30Days: number;
  estimate: {
    meteredRuns: number;
    plannedCalls: number | null;
    cost: { currency: string; minimum: number; maximum: number; samples: number } | null;
  };
  tracked: TrackedQuestion[];
  updated: TrackedQuestion[];
}

export type PageOwner = 'project' | 'competitor' | 'other';
export type PageState = 'found' | 'gone' | 'unreadable';

export interface PageReading {
  state: PageState;
  linksProduct: boolean;
  mentionsProduct: boolean;
  competitorsLinked: string[];
  competitorsMentioned: string[];
  checkedAt: string;
}

export interface CitedPage {
  pageId: string;
  url: string;
  host: string;
  title: string | null;
  citations: number;
  questionCount: number;
  questions: string[];
  engines: string[];
  owner: PageOwner;
  competitor: string | null;
  firstCitedAt: string;
  lastCitedAt: string;
  evidence: { runId: string; observation: number };
  check: PageReading | null;
}

export interface CitedPages {
  days: number;
  total: number;
  limit: number;
  offset: number;
  pages: CitedPage[];
}

// The fields the questions themselves fill on every route, so they are never asked for.
export const questionFields = ['prompt', 'brand', 'comparisonDomains'];

export const trackingIntervals = [
  { minutes: 1440, label: 'Every day' },
  { minutes: 10080, label: 'Every week' },
  { minutes: 20160, label: 'Every 2 weeks' },
  { minutes: 43200, label: 'Every 30 days' },
];
export const defaultTrackingInterval = 20160;

export const pageWindows = [30, 90, 365];
export const ownerLabels: Record<PageOwner, string> = {
  project: 'Your site',
  competitor: 'Competitor',
  other: 'Other site',
};

// Text typed one item per line, with blank lines and surrounding spaces left out.
export function linesOf(text: string) {
  return text.split(/\r?\n/).map(line => line.trim()).filter(Boolean);
}

function questionText(text: string) {
  return text.trim().replace(/\s+/g, ' ');
}

function askedOnSchedule(item: BuyerQuestions['questions'][number]) {
  return item.routes.some(route => route.enabled === true);
}

// Saved questions the edited list leaves out while a schedule still asks them. Saving pauses those schedules.
export function scheduledRemovals(saved: BuyerQuestions, questions: string[]) {
  const kept = new Set(questions.map(questionText));
  const removed = saved.questions.filter(item => !kept.has(item.question));
  return removed.filter(askedOnSchedule).length;
}

export function removalLine(count: number) {
  if (count === 1) return 'You removed a question that is asked on a schedule. Saving pauses its schedules.';
  return 'You removed ' + count + ' questions that are asked on a schedule. Saving pauses their schedules.';
}

export function pausedLine(paused: number) {
  const schedules = plural(paused, 'schedule', 'schedules');
  return 'Paused ' + schedules + ' of the questions you removed.';
}

function isLiveAnswerRoute(provider: Provider) {
  const enabled = provider.enabled !== false;
  const answers = provider.capabilities.includes('answers');
  const imported = (provider.operations?.answers?.sampleFields?.length ?? 0) > 0;
  return enabled && provider.configured && answers && !imported;
}

// Routes that can ask an answer engine on a schedule. An import route only records an answer someone already has.
export function liveAnswerRoutes(providers: Provider[]) {
  return providers.filter(isLiveAnswerRoute);
}

// The route's own fields, such as its engine or model, without the ones the questions fill.
export function routeFields(provider: Provider): Field[] {
  const fields = provider.operations?.answers?.fields ?? [];
  return fields.filter(field => !questionFields.includes(field.name));
}

export function intervalLabel(minutes: number) {
  const known = trackingIntervals.find(item => item.minutes === minutes);
  if (known) return known.label.toLowerCase();
  const days = minutes / 1440;
  if (Number.isInteger(days)) return 'every ' + days + ' days';
  return 'every ' + minutes + ' minutes';
}

function optionText(value: unknown) {
  if (typeof value === 'string' && value.trim()) return value.trim();
  return null;
}

export function routeLine(route: QuestionRoute, providerName: string) {
  const parts = [providerName];
  const engine = optionText(route.engine);
  const model = optionText(route.model);
  if (engine) parts.push(engine);
  if (model) parts.push(model);
  let timing = 'saved, not scheduled';
  if (route.intervalMinutes !== null) timing = intervalLabel(route.intervalMinutes);
  if (route.enabled === false) timing = 'paused';
  return parts.join(' · ') + ', ' + timing;
}

function plural(count: number, one: string, many: string) {
  if (count === 1) return count + ' ' + one;
  return count + ' ' + many;
}

// A schedule that runs less than once in 30 days still counts as one run, so the preview never says 0.
function wholeRuns(runs: number) {
  if (runs <= 0) return 0;
  const rounded = Math.round(runs);
  return Math.max(1, rounded);
}

// Questions already asked on the route, among them the ones whose schedule takes a new product name or competitors.
function updateLine(toUpdate: number) {
  if (!toUpdate) return '';
  return plural(toUpdate, 'of them gets', 'of them get') + ' the current product name and competitors.';
}

export function previewLine(preview: TrackingPreview) {
  const updates = updateLine(preview.toUpdate);
  if (!preview.toTrack && updates) return 'Every saved question is already asked on this route. ' + updates;
  if (!preview.toTrack) {
    return 'Every saved question is already asked on this route. Nothing new to schedule.';
  }
  const schedules = plural(preview.toTrack, 'new schedule', 'new schedules');
  const runs = plural(wholeRuns(preview.runsPer30Days), 'run', 'runs');
  let line = schedules + ', about ' + runs + ' every 30 days.';
  if (preview.alreadyTracked) {
    line += ' ' + plural(preview.alreadyTracked, 'question is', 'questions are') + ' already asked on this route.';
  }
  if (updates) line += ' ' + updates;
  return line;
}

export function confirmLabel(preview: TrackingPreview) {
  if (preview.toTrack) return 'Schedule ' + plural(preview.toTrack, 'question', 'questions');
  return 'Update ' + plural(preview.toUpdate, 'question', 'questions');
}

export function trackedLine(result: TrackingPreview) {
  const parts: string[] = [];
  if (result.tracked.length) parts.push('Scheduled ' + plural(result.tracked.length, 'question', 'questions') + '.');
  if (result.updated.length) {
    parts.push('Updated ' + plural(result.updated.length, 'question', 'questions')
      + ' with the current product name and competitors.');
  }
  parts.push('They also show under Schedules and the Watchlist, where you can pause them.');
  return parts.join(' ');
}

function joined(sites: string[]) {
  return sites.join(', ');
}

function plainHttp(url: string) {
  return /^http:\/\//i.test(url);
}

// What a reading of the page found, written for the person who decides whether to ask for a mention.
export function readingLines(reading: PageReading, url: string) {
  if (reading.state === 'gone') return ['The page is gone: its site answers that it no longer exists.'];
  const unreadable = reading.state === 'unreadable';
  if (unreadable && plainHttp(url)) {
    return ['Pinler reads only https pages, and this one is http. Open it to read it yourself.'];
  }
  if (unreadable) {
    return ['The page could not be read: its site refused, took too long or sent something other than a web page.'];
  }
  const lines: string[] = [];
  if (reading.linksProduct) lines.push('Links to your product.');
  if (!reading.linksProduct && reading.mentionsProduct) lines.push('Names your product without a link.');
  if (!reading.linksProduct && !reading.mentionsProduct) lines.push('Does not name or link your product.');
  if (reading.competitorsLinked.length) lines.push('Links ' + joined(reading.competitorsLinked) + '.');
  const namedOnly = reading.competitorsMentioned.filter(site => !reading.competitorsLinked.includes(site));
  if (namedOnly.length) lines.push('Names ' + joined(namedOnly) + '.');
  return lines;
}

// A page that answers cite, names competitors and leaves the product out is the first place to ask for a mention.
export function missesProduct(reading: PageReading | null) {
  if (!reading || reading.state !== 'found') return false;
  const silent = !reading.linksProduct && !reading.mentionsProduct;
  const competitorsPresent = reading.competitorsLinked.length + reading.competitorsMentioned.length > 0;
  return silent && competitorsPresent;
}

export function pageRange(list: Pick<CitedPages, 'offset' | 'total'>, shown: number) {
  if (!shown) return '';
  const first = list.offset + 1;
  const last = list.offset + shown;
  return first + '–' + last + ' of ' + list.total;
}
