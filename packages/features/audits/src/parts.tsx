// SPDX-License-Identifier: Apache-2.0
import { Status } from '@ever-pinler/kit-ui';
import { type CrawlView, getCrawl, getSiteHealth } from '@ever-pinler/runtime-api-client/audits';
import { query } from '@ever-pinler/runtime-data';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { useSearchParams } from '@solidjs/router';
import styles from './audits.module.css';
import type texts from './texts/en.ts';
import { text } from './texts/texts.ts';

type Key = keyof typeof texts;
type Named = 'state' | 'group' | 'severity' | 'change' | 'outcome' | 'order' | 'place' | 'run' | 'method' | 'coverage' | 'seen' | 'compared';

/** The words for a value the server names, such as `redirect_loop`, or the value itself for one this page does not know. */
export function nameOf(kind: Named, value: string): string {
  try {
    return text(`${kind}.${value}` as Key & `${Named}.${string}`);
  } catch {
    return value;
  }
}

export const groups = [
  'answers',
  'redirects',
  'indexing',
  'titles',
  'descriptions',
  'headings',
  'content',
  'links',
  'images',
  'languages',
  'sitemaps',
  'data',
  'speed',
  'experience',
] as const;

const dateWords = { timeZone: 'UTC', dateStyle: 'medium' } as const;

/** A moment of a crawl as a date, in UTC like every date of the audit. */
export function dateOf(moment: string) {
  return inBrowserLanguage.moment(new Date(moment), dateWords);
}

const momentWords = { timeZone: 'UTC', dateStyle: 'medium', timeStyle: 'short' } as const;

/** A moment of an audit with its time, in UTC, for lists where two audits of one day must read apart. */
export function momentOf(moment: string) {
  return text('inUtc', { when: inBrowserLanguage.moment(new Date(moment), momentWords) });
}

/** Whether a button that toggles is on, as ARIA writes it. */
export const pressed = (isOn: boolean) => (isOn ? 'true' : 'false');

/** The first characters of an id, enough to tell two audits of the same minute apart. */
export const shortId = (id: string) => id.slice(0, 8);

/** The state of an audit of the history: running, completed or failed. */
export function RunState(props: { status: string }) {
  return <Status status={props.status} label={nameOf('run', props.status)} />;
}

export function countOf(value: number) {
  return inBrowserLanguage.number(value);
}

export const isOver = (crawl: CrawlView) => ['done', 'stopped', 'failed'].includes(crawl.state);

const statusColours: Record<string, string> = { done: 'completed', running: 'running', stopping: 'running', failed: 'failed' };

export function CrawlState(props: { state: string }) {
  return <Status status={statusColours[props.state] ?? props.state} label={nameOf('state', props.state)} />;
}

/** The health of a project's site, read by every screen of the audit, so it is read once. */
export function readHealth(project: () => string) {
  return query(() => ({
    key: ['audits', 'health', project()],
    read: (signal) => getSiteHealth({ path: { id: project() }, signal }),
    poll: (data) => (data?.running ? 3000 : false),
  }));
}

/** The crawl a screen shows: the one its address names, or else the last one that ended. */
export function readChosenCrawl(project: () => string) {
  const [search] = useSearchParams<{ crawl?: string }>();
  const health = readHealth(project);
  const named = () => search.crawl;
  const chosen = query(() => ({
    key: ['audits', 'crawl', named()],
    read: (signal) => getCrawl({ path: { crawlId: named() ?? '' }, signal }),
    when: named() !== undefined,
  }));
  const crawl = () => (named() === undefined ? (health.data()?.last ?? undefined) : chosen.data());
  const error = () => health.error() ?? chosen.error();
  const loading = () => (named() === undefined ? health.loading() : chosen.loading());
  return { crawl, error, loading, search: () => (named() ? `?crawl=${encodeURIComponent(named() ?? '')}` : '') };
}

/** Which crawl the screen shows, as a quiet line. */
export function CrawlLine(props: { crawl: CrawlView }) {
  return (
    <p class={styles.crawlLine}>
      {text('ofCrawl', { when: dateOf(props.crawl.createdAt) })}
      <span class={styles.dot} aria-hidden="true" />
      {text('pageCount', { count: props.crawl.pages })}
      <span class={styles.dot} aria-hidden="true" />
      <CrawlState state={props.crawl.state} />
    </p>
  );
}

/** A severity as a small mark and its name. */
export function Severity(props: { severity: string }) {
  return (
    <span class={styles.severity} data-severity={props.severity}>
      <span aria-hidden="true" />
      {nameOf('severity', props.severity)}
    </span>
  );
}

/** The path of an address of the site, which reads better in a table than the whole address. */
export function pathOf(address: string) {
  try {
    const url = new URL(address);
    return `${url.pathname}${url.search}`;
  } catch {
    return address;
  }
}
