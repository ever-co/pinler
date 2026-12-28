// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { Empty, ErrorMessage, Link, LoadingRows } from '@ever-pinler/kit-ui';
import { type ChangesView, type CompanyFiguresView, type FigureOverTime, getVisibilityOverview, type OverviewView } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { For, Match, Show, Switch } from 'solid-js';
import { Comments, LatestComments } from './comments.tsx';
import { createFilters } from './filters.tsx';
import { Notices } from './notices.tsx';
import { text } from './texts/texts.ts';
import { Trend } from './trend.tsx';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const percent = new Intl.NumberFormat('en', { style: 'percent', maximumFractionDigits: 0 });
const exactPercent = new Intl.NumberFormat('en', { style: 'percent', maximumFractionDigits: 1 });
const tenth = new Intl.NumberFormat('en', { minimumFractionDigits: 1, maximumFractionDigits: 1 });
const signed = new Intl.NumberFormat('en', { minimumFractionDigits: 1, maximumFractionDigits: 1, signDisplay: 'exceptZero' });
const whole = new Intl.NumberFormat('en', { maximumFractionDigits: 0 });

/** How the numbers of a measure are written, and which way is good. */
const kinds = {
  share: { write: (value: number) => percent.format(value), by: (value: number) => text('points', { count: Math.round(value * 100), number: tenth.format(value * 100) }), better: 1 },
  place: { write: (value: number) => tenth.format(value), by: (value: number) => tenth.format(value), better: -1 },
  score: { write: (value: number) => whole.format(value), by: (value: number) => text('points', { count: Math.round(value), number: tenth.format(value) }), better: 1 },
} as const;
type Kind = keyof typeof kinds;

/** A project without a brand has nothing to look for in its answers. */
export function NoBrand(props: { base: string }) {
  return (
    <Empty icon="message-square" title={text('noBrandTitle')}>
      <p>{text('noBrandNote')}</p>
      <Link class="button" href={`${props.base}/visibility/brand`}>
        {text('setBrand')}
      </Link>
      <Link class="text-link" href={`${props.base}/visibility/prompts`}>
        {text('toPrompts')}
      </Link>
    </Empty>
  );
}

/** How a figure moved against the period before. It is called a change only when chance does not explain it. */
export function Moved(props: { figure: FigureOverTime; kind: Kind; days: number }) {
  const by = () => props.figure.value - (props.figure.before ?? props.figure.value);
  const better = () => Math.sign(by()) === kinds[props.kind].better;
  const against = () => text('against', { count: props.days, days: numbers.format(props.days) });
  return (
    <Switch>
      <Match when={props.figure.few}>
        <span class={styles.figureLine}>{text('fewAnswers')}</span>
      </Match>
      <Match when={props.figure.before === null || props.figure.before === undefined}>
        <span class={styles.figureLine}>{text('nothingBefore', { against: against() })}</span>
      </Match>
      <Match when={!props.figure.changed}>
        <span class={styles.figureLine}>{text('noClearChange', { against: against() })}</span>
      </Match>
      <Match when={true}>
        <span class={[styles.figureLine, better() ? styles.better : styles.worse]}>
          <svg viewBox="0 0 10 10" width="10" height="10" aria-hidden="true">
            <path fill="currentColor" d={by() > 0 ? 'M5 1.5 9 8H1z' : 'M5 8.5 9 2H1z'} />
          </svg>
          {text(by() > 0 ? 'movedUp' : 'movedDown', { by: kinds[props.kind].by(Math.abs(by())), against: against() })}
        </span>
      </Match>
    </Switch>
  );
}

/** One headline figure: its number, how far it may be off, how it moved, and what it stands on. */
export function Headline(props: { label: string; figure: FigureOverTime | null | undefined; kind: Kind; days: number; none: string }) {
  const write = (value: number) => kinds[props.kind].write(value);
  return (
    <div class={styles.headline} role="group" aria-label={props.label}>
      <span class={styles.figureLabel}>{props.label}</span>
      <Show
        when={props.figure}
        fallback={
          <>
            <span class={styles.figureValue} data-few="true">
              —
            </span>
            <span class={styles.figureLine}>{props.none}</span>
          </>
        }
      >
        {(figure) => (
          <>
            <strong class={styles.figureValue} data-few={figure().few ? 'true' : undefined}>
              {write(figure().value)}
            </strong>
            <Moved figure={figure()} kind={props.kind} days={props.days} />
            <span class={styles.figureLine}>{text('between', { low: write(figure().low), high: write(figure().high) })}</span>
            <span class={styles.figureLine}>
              {text('standsOn', {
                answers: text('heldAnswersOf', { answers: numbers.format(figure().answers), count: figure().answers }),
                pairs: text('heldPairs', { pairs: numbers.format(figure().pairs), count: figure().pairs }),
              })}
            </span>
          </>
        )}
      </Show>
    </div>
  );
}

const partNames = ['same', 'engines', 'prompts', 'others'] as const;

/** The figures whose change can be split, and how many of its points one unit of it is. */
const splittable = [
  { name: 'visibility', points: 100 },
  { name: 'shareOfVoice', points: 100 },
  { name: 'position', points: 1 },
  { name: 'tone', points: 1 },
] as const;

/** Where the changes of the headline figures come from, one column each. The parts add up to the change. Only a figure
 * that changed has one, and without any there is nothing to show. */
function Parts(props: { brand: CompanyFiguresView; changes: ChangesView; before: OverviewView['before']; period: OverviewView['period'] }) {
  const moved = () =>
    splittable.flatMap(({ name, points }) => {
      const parts = props.changes[name];
      if (!parts || !props.brand[name]?.changed) return [];
      const sum = partNames.reduce((total, part) => total + parts[part], 0);
      return [{ label: text(`measure.${name}`), of: (part: (typeof partNames)[number]) => signed.format(parts[part] * points), sum: signed.format(sum * points) }];
    });
  const branded = (share: number | null | undefined) => (share === null || share === undefined ? '—' : percent.format(share));
  return (
    <Show when={moved().length > 0}>
      <section class="panel" aria-labelledby="visibility-parts">
        <h2 id="visibility-parts" class={styles.heading}>
          {text('partsTitle')}
        </h2>
        <p class={styles.hint}>{text('partsNote')}</p>
        <div class={styles.tableBox}>
          <table class={`${styles.slots} ${styles.stacks} ${styles.changeParts}`}>
            <caption class={styles.offscreen}>{text('partsTitle')}</caption>
            <thead>
              <tr>
                <th scope="col">{text('column.part')}</th>
                <For each={moved()}>{(figure) => <th scope="col" class={styles.amount}>{figure.label}</th>}</For>
              </tr>
            </thead>
            <tbody>
              <For each={partNames}>
                {(part) => (
                  <tr>
                    <th scope="row">{text(`part.${part}`)}</th>
                    <For each={moved()}>{(figure) => <td class={styles.amount} data-label={figure.label}>{figure.of(part)}</td>}</For>
                  </tr>
                )}
              </For>
              <tr data-sum="true">
                <th scope="row">{text('part.sum')}</th>
                <For each={moved()}>{(figure) => <td class={styles.amount} data-label={figure.label}>{figure.sum}</td>}</For>
              </tr>
            </tbody>
          </table>
        </div>
        <p class={styles.muted}>{text('brandedShares', { now: branded(props.period.brandedShare), before: branded(props.before.brandedShare) })}</p>
      </section>
    </Show>
  );
}

export function shown(figure: FigureOverTime | null | undefined, kind: Kind) {
  if (!figure) return '—';
  return kind === 'share' ? exactPercent.format(figure.value) : kinds[kind].write(figure.value);
}

const columns = [
  { name: 'visibility', of: (company: CompanyFiguresView) => shown(company.visibility, 'share') },
  { name: 'shareOfVoice', of: (company: CompanyFiguresView) => shown(company.shareOfVoice, 'share') },
  { name: 'shareOfRecommendations', of: (company: CompanyFiguresView) => shown(company.shareOfRecommendations, 'share') },
  { name: 'position', of: (company: CompanyFiguresView) => shown(company.position, 'place') },
  { name: 'firstPlace', of: (company: CompanyFiguresView) => shown(company.firstPlace, 'share') },
  { name: 'tone', of: (company: CompanyFiguresView) => shown(company.tone, 'score') },
  { name: 'mentions', of: (company: CompanyFiguresView) => numbers.format(company.mentions) },
] as const;

/** The brand and its competitors side by side, the most visible first. */
function Companies(props: { companies: readonly CompanyFiguresView[] }) {
  return (
    <section class="panel" aria-labelledby="visibility-companies">
      <h2 id="visibility-companies" class={styles.heading}>
        {text('companiesTitle')}
      </h2>
      <div class={styles.tableBox}>
        <table class={`${styles.slots} ${styles.stacks}`}>
          <caption class={styles.offscreen}>{text('companiesTitle')}</caption>
          <thead>
            <tr>
              <th scope="col">{text('company')}</th>
              <For each={columns}>{(column) => <th scope="col" class={styles.amount}>{text(`measure.${column.name}`)}</th>}</For>
            </tr>
          </thead>
          <tbody>
            <For each={props.companies}>
              {(company) => (
                <tr data-own={company.own ? 'true' : undefined}>
                  <th scope="row">
                    {company.name}
                    <Show when={company.own}>
                      <span class={styles.muted}> · {text('yourBrand')}</span>
                    </Show>
                  </th>
                  <For each={columns}>{(column) => <td class={styles.amount} data-label={text(`measure.${column.name}`)}>{column.of(company)}</td>}</For>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </div>
    </section>
  );
}

/** How often each engine names each company. */
function ByEngine(props: { overview: OverviewView; titles: ReadonlyMap<string, string> }) {
  const engineAt = (at: number) => {
    const route = props.overview.engines[at]?.route ?? '';
    return props.titles.get(route) ?? route;
  };
  return (
    <section class="panel" aria-labelledby="visibility-by-engine">
      <h2 id="visibility-by-engine" class={styles.heading}>
        {text('byEngineTitle')}
      </h2>
      <div class={styles.tableBox}>
        <table class={`${styles.slots} ${styles.stacks}`}>
          <caption class={styles.offscreen}>{text('byEngineTitle')}</caption>
          <thead>
            <tr>
              <th scope="col">{text('company')}</th>
              <For each={props.overview.engines}>
                {(engine) => (
                  <th scope="col" class={styles.amount}>
                    {props.titles.get(engine.route) ?? engine.route}
                    <span class={styles.engineAnswers}>{text('heldAnswersOf', { count: engine.answers, answers: numbers.format(engine.answers) })}</span>
                  </th>
                )}
              </For>
            </tr>
          </thead>
          <tbody>
            <For each={props.overview.companies}>
              {(company) => (
                <tr data-own={company.own ? 'true' : undefined}>
                  <th scope="row">{company.name}</th>
                  <For each={company.byEngine}>
                    {(figure, at) => (
                      <td class={styles.amount} data-few={figure?.few ? 'true' : undefined} data-label={engineAt(at())}>
                        {shown(figure, 'share')}
                      </td>
                    )}
                  </For>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </div>
    </section>
  );
}

/** How answer engines speak of the brand in a period: four figures with how sure they are, where a change comes from,
 * the trend, and the same figures of every company. */
export default function Overview(props: SectionProps) {
  const id = () => props.project.id;
  const filters = createFilters(id);
  const overview = query(() => ({
    key: ['visibility', 'overview', id(), filters.asked()],
    read: (signal) => getVisibilityOverview({ path: { id: id() }, query: filters.asked(), signal }),
    keepPrevious: true,
  }));
  const own = () => overview.data()?.companies.find((company) => company.own);
  const days = filters.covered;
  const answered = () => overview.data()?.period.answered ?? 0;
  const waiting = () => {
    const count = overview.data()?.period.waitingDays ?? 0;
    return count > 0 ? text('waitingDays', { count, days: numbers.format(count) }) : undefined;
  };
  return (
    <div class={styles.page}>
      <Notices project={id()} base={props.base} open="overview" />
      <filters.Bar />
      <ErrorMessage error={overview.error()} />
      <Show when={overview.data()} fallback={<Show when={!overview.error()}><LoadingRows label={text('figuresLoading')} rows={4} /></Show>}>
        {(found) => (
          <Switch>
            <Match when={!own()}>
              <NoBrand base={props.base} />
            </Match>
            <Match when={answered() === 0 && filters.narrowed()}>
              <Empty icon="search" title={text('nothingMatchesTitle')}>
                <p>{text('nothingMatchesNote')}</p>
              </Empty>
            </Match>
            <Match when={answered() === 0}>
              <Empty icon="message-square" title={text('noFiguresTitle')}>
                <p>{waiting() ?? text('noFiguresNote')}</p>
                <Link class="button" href={`${props.base}/visibility/engines`}>
                  {text('chooseEngines')}
                </Link>
              </Empty>
            </Match>
            <Match when={own()}>
              {(brand) => (
                <>
                  <section class={styles.figures} aria-label={text('headlines', { brand: brand().name })} aria-busy={overview.previous() ? 'true' : undefined}>
                    <Headline label={text('measure.visibility')} figure={brand().visibility} kind="share" days={days()} none={text('nobodyNamed')} />
                    <Headline label={text('measure.shareOfVoice')} figure={brand().shareOfVoice} kind="share" days={days()} none={text('nobodyNamed')} />
                    <Headline label={text('measure.position')} figure={brand().position} kind="place" days={days()} none={text('nobodyNamed')} />
                    <Headline label={text('measure.tone')} figure={brand().tone} kind="score" days={days()} none={text('noTone')} />
                  </section>
                  <p class={styles.figureNote}>
                    {text('coverageLine', {
                      answered: numbers.format(found().period.answered),
                      planned: numbers.format(found().period.planned),
                      share: percent.format(found().period.coverage ?? 0),
                    })}
                    <Show when={waiting()}>{(told) => <> {told()}</>}</Show>
                  </p>
                  <Trend project={id()} asked={filters.asked()} onZoom={filters.zoomInto} />
                  <Show when={found().changeParts}>{(changes) => <Parts brand={brand()} changes={changes()} before={found().before} period={found().period} />}</Show>
                  <Companies companies={found().companies} />
                  <ByEngine overview={found()} titles={filters.titles()} />
                </>
              )}
            </Match>
          </Switch>
        )}
      </Show>
      <Show when={filters.asked().prompts} fallback={<LatestComments project={id()} base={props.base} />}>
        {(prompt) => <Comments project={id()} subject={{ kind: 'prompt', id: prompt() }} />}
      </Show>
    </div>
  );
}
