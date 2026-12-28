// SPDX-License-Identifier: Apache-2.0
import { ForOwners } from '@ever-pinler/contract-feature/view';
import { lastDays } from '@ever-pinler/kit-charts';
import { Link, NativeSelect } from '@ever-pinler/kit-ui';
import { listSiteDataSources, type SearchDaysView } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import type { JSX } from '@solidjs/web';
import { createSignal } from 'solid-js';
import styles from './site-data.module.css';
import type texts from './texts/en.ts';
import { text } from './texts/texts.ts';

type Key = keyof typeof texts;
type Named =
  | 'measure'
  | 'group'
  | 'kind'
  | 'reason'
  | 'state'
  | 'gives'
  | 'account'
  | 'device'
  | 'searchType'
  | 'match'
  | 'brand'
  | 'points'
  | 'compare'
  | 'rule'
  | 'side'
  | 'curve'
  | 'indexState'
  | 'askedBy'
  | 'channel'
  | 'engine'
  | 'visitMeasure'
  | 'visitGroup';

/** The words for a value the server names, such as `almost_there`, or the value itself for one this page does not know. */
export function nameOf(kind: Named, value: string): string {
  try {
    return text(`${kind}.${value}` as Key & `${Named}.${string}`);
  } catch {
    return value;
  }
}

export function countOf(value: number) {
  return inBrowserLanguage.number(value);
}

/** A click rate, which the server gives as a share of 1. */
export function rateOf(value: number | null | undefined) {
  if (value === null || value === undefined) return '';
  return inBrowserLanguage.number(value, { style: 'percent', maximumFractionDigits: 1 });
}

const dayWords = { timeZone: 'UTC', dateStyle: 'medium' } as const;

/** A day of the figures, `YYYY-MM-DD`, as a date; days are those of the source. */
export function dayOf(day: string) {
  return inBrowserLanguage.moment(new Date(`${day}T00:00:00Z`), dayWords);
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

export const periods = ['7', '28', '90', '180', '365', '480'] as const;

/** The value the address names when it is one of the choices, or else the usual one. */
export function pick<Choice extends string>(choices: readonly Choice[], value: string | undefined, usual: Choice): Choice {
  return choices.find((one) => one === value) ?? usual;
}

/** The days asked for: the two the address names, or else the last days of the period up to yesterday, in UTC. */
export function rangeOf(search: { days?: string; from?: string; to?: string }) {
  if (search.from && search.to) return { from: search.from, to: search.to };
  return lastDays(Number(pick(periods, search.days, '28')), 'UTC');
}

export const compareChoices = ['previous', 'year', 'none'] as const;

export interface PeriodSearch {
  days?: string;
  from?: string;
  to?: string;
  compare?: string;
}

/**
 * The filters above the figures: the period and what it is compared with, then those of the page. On a phone the first
 * two stand alone and the others unfold, so that the figures are on the first screen.
 */
export function FilterForm(props: {
  search: PeriodSearch;
  /** How many filters of the page narrow the figures now. */
  narrowing: number;
  onPick: (changes: PeriodSearch) => void;
  /** Takes what was typed. `read` gives a field without the spaces around it, and nothing for an empty one. */
  onApply: (read: (name: string) => string | undefined) => void;
  children: JSX.Element;
}) {
  const [isOpen, setIsOpen] = createSignal(false);
  const range = () => rangeOf(props.search);
  const folded = () => props.narrowing + (props.search.from ? 1 : 0);
  const moreLabel = () => {
    if (isOpen()) return text('fewerFilters');
    return folded() > 0 ? text('moreFiltersSet', { count: folded() }) : text('moreFilters');
  };
  const submit = (event: SubmitEvent & { currentTarget: HTMLFormElement }) => {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    props.onApply((name) => String(form.get(name) ?? '').trim() || undefined);
  };
  return (
    <form class={styles.filters} data-open={isOpen() ? '' : undefined} role="search" aria-label={text('filters')} onSubmit={submit}>
      <label>
        {text('period')}
        <NativeSelect
          value={props.search.from ? '' : pick(periods, props.search.days, '28')}
          choices={[
            ...(props.search.from ? [{ value: '', label: text('ownDays') }] : []),
            ...periods.map((value) => ({ value, label: text(`period.${value}`) })),
          ]}
          onPick={(value) => props.onPick({ days: value, from: undefined, to: undefined })}
        />
      </label>
      <label>
        {text('compare')}
        <NativeSelect
          value={pick(compareChoices, props.search.compare, 'previous')}
          choices={compareChoices.map((value) => ({ value, label: nameOf('compare', value) }))}
          onPick={(value) => props.onPick({ compare: value })}
        />
      </label>
      <button type="button" class={`text-button ${styles.more}`} aria-expanded={isOpen() ? 'true' : 'false'} onClick={() => setIsOpen(!isOpen())}>
        {moreLabel()}
      </button>
      <div class={styles.rest}>
        <label>
          {text('from')}
          <input type="date" value={range().from} onChange={(event) => props.onPick({ from: event.currentTarget.value, to: range().to })} />
        </label>
        <label>
          {text('to')}
          <input type="date" value={range().to} onChange={(event) => props.onPick({ from: range().from, to: event.currentTarget.value })} />
        </label>
        {props.children}
        <button type="submit">{text('apply')}</button>
      </div>
    </form>
  );
}

/** A day of search is cut at the row limit of its source. A day of visits can also lack rows the source held back, or be estimated. */
export const cutDays = (data: string, count: number) => text(data === 'visits' ? 'visitDaysCut' : 'daysCut', { count });

/** What is known of the days of the range, said only for what is there. */
export function daysLine(known: SearchDaysView, data: 'search' | 'visits') {
  const parts = [text('daysCount', { count: known.days })];
  if (known.notRead > 0) parts.push(text('daysNotRead', { count: known.notRead }));
  if (known.cut > 0) parts.push(cutDays(data, known.cut));
  if (known.fresh > 0) parts.push(text('daysFresh', { count: known.fresh }));
  return parts.join(', ');
}

/** The sources of the project, read once by every screen. */
export function readSources(project: () => string) {
  return query(() => ({
    key: ['site-data', 'sources', project()],
    read: (signal) => listSiteDataSources({ path: { projectId: project() }, signal }),
  }));
}

/** What a screen says while no source gives it figures: what works without one, and where to connect one. */
export function WithoutSource(props: { base: string; title: string }) {
  return (
    <section class={styles.without} aria-label={props.title}>
      <h2 class={styles.heading}>{props.title}</h2>
      <ForOwners first>
        <p class={styles.muted}>{text('withoutSource')}</p>
        <div class="actions">
          <Link class="button-link primary" href={`${props.base}/site-data/sources`}>
            {text('connectSource')}
          </Link>
        </div>
      </ForOwners>
    </section>
  );
}
