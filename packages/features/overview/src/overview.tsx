// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { Slot } from '@ever-pinler/contract-feature/view';
import { addDays, daysOf, LineChart, PositionChart, positions, ShareBar, StatTile, valuesOn } from '@ever-pinler/kit-charts';
import { ErrorMessage, Link } from '@ever-pinler/kit-ui';
import { type OverviewDay, type ProjectOverview, readProjectOverview } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { createMemo, For, Show } from 'solid-js';
import styles from './overview.module.css';
import { createPeriod } from './period.tsx';
import { partsOf } from './shares.ts';
import { text } from './texts/texts.ts';

type Measure = 'clicks' | 'impressions' | 'averagePosition' | 'mentions';

const dateWords = { timeZone: 'UTC', month: 'short', day: 'numeric' } as const;

function dateText(day: string) {
  return inBrowserLanguage.moment(new Date(`${day}T00:00:00Z`), dateWords);
}

/** Whether anything was measured in the period or in the one before it. Each part of the page then says what is missing. */
function isMeasured({ days, beforeDays, positions: checked, answers }: ProjectOverview) {
  return answers !== null || [days, beforeDays, checked].some((list) => list.length > 0);
}

/** The number of days of the period the answer is about, also while the page waits for another period. */
function countOf(overview: ProjectOverview) {
  return daysOf({ from: overview.from, to: overview.to }).length;
}

/** Every day of the period and of the period before, with what was measured on each and gaps where nothing was. */
function seriesOf(overview: ProjectOverview, count: number) {
  const days = daysOf({ from: overview.from, to: overview.to });
  const before = daysOf({ from: addDays(overview.from, -count), to: addDays(overview.from, -1) });
  const of = (list: readonly OverviewDay[], measure: Measure, places: readonly string[]) =>
    valuesOn(places, list, (day) => day.date, (day) => day[measure]);
  return {
    days,
    now: (measure: Measure) => of(overview.days, measure, days),
    before: (measure: Measure) => of(overview.beforeDays, measure, before),
  };
}

function Tiles(props: { overview: ProjectOverview; count: number }) {
  const series = createMemo(() => seriesOf(props.overview, props.count));
  const against = () => text('daysBefore', { count: props.count });
  return (
    <section class="tiles" aria-label={text('measures')}>
      <StatTile
        label={text('clicks')}
        value={props.overview.now.clicks}
        before={props.overview.before.clicks}
        against={against()}
        trend={series().now('clicks')}
      />
      <StatTile
        label={text('impressions')}
        value={props.overview.now.impressions}
        before={props.overview.before.impressions}
        against={against()}
        trend={series().now('impressions')}
      />
      <StatTile
        label={text('averagePosition')}
        value={props.overview.now.averagePosition}
        before={props.overview.before.averagePosition}
        against={against()}
        change="plain"
        better="down"
        numbers={positions}
        trend={series().now('averagePosition')}
        ranks
      />
      <StatTile
        label={text('mentions')}
        value={props.overview.now.mentions}
        before={props.overview.before.mentions}
        against={against()}
        trend={series().now('mentions')}
      />
    </section>
  );
}

function Charts(props: { overview: ProjectOverview; count: number; updating: boolean }) {
  const series = createMemo(() => seriesOf(props.overview, props.count));
  const positionCounts = createMemo(() => {
    const byDay = new Map(props.overview.positions.map((day) => [day.date, day]));
    return series().days.map((day) => byDay.get(day) ?? null);
  });
  const period = () => ({ from: dateText(props.overview.from), to: dateText(props.overview.to) });
  return (
    <>
      <section class="panel">
        <LineChart
          level={2}
          title={text('clicks')}
          note={text('clicksNote', period())}
          size="large"
          area
          printTable
          updating={props.updating}
          days={series().days}
          series={[
            { id: 'clicks', label: text('clicks'), values: series().now('clicks') },
            { id: 'before', label: text('beforeSeries', { count: props.count }), values: series().before('clicks'), tone: 'rest' },
          ]}
        />
      </section>
      <div class={styles.split}>
        <section class="panel">
          <PositionChart
            level={2}
            title={text('positionsTitle')}
            note={text('positionsNote', { timeZone: props.overview.timeZone })}
            updating={props.updating}
            days={series().days}
            counts={positionCounts()}
          />
        </section>
        <section class="panel">
          <ShareBar
            level={2}
            title={text('answersTitle')}
            note={text('answersNote', period())}
            nameLabel={text('site')}
            updating={props.updating}
            empty={text(props.overview.answers === null ? 'noAnswers' : 'nobodyNamed')}
            parts={partsOf(props.overview.answers ?? [], (count) => text('otherSites', { count }))}
          />
        </section>
      </div>
    </>
  );
}

/** How a project is found: its main measurements with their trend, positions over time, and who the answers name. */
export default function Overview(props: SectionProps) {
  const { period, Picker } = createPeriod();
  const overview = query(() => ({
    key: ['overview', props.project.id, period()],
    read: (signal) => readProjectOverview({ path: { id: props.project.id }, query: { days: period() }, signal }),
    keepPrevious: true,
  }));
  return (
    <div class={styles.page}>
      <div class={styles.top}>
        <Picker />
        <Link class="text-link" href="/portfolio">
          {text('allProjects')}
        </Link>
      </div>
      <ErrorMessage error={overview.error()} />
      <Show when={overview.data()} fallback={<Show when={overview.loading()}><Loading /></Show>}>
        {(found) => (
          <>
            <Tiles overview={found()} count={countOf(found())} />
            <Show when={isMeasured(found())} fallback={<p class={styles.nothing}>{text('nothingYet')}</p>}>
              <Charts overview={found()} count={countOf(found())} updating={overview.previous()} />
            </Show>
          </>
        )}
      </Show>
      <Slot name="overviewCards" given={{ project: props.project, base: props.base, days: period() }} />
    </div>
  );
}

const measures: readonly Measure[] = ['clicks', 'impressions', 'averagePosition', 'mentions'];

/** The first read: the tiles and the charts keep their places, each drawn in grey until its figures are there. */
function Loading() {
  return (
    <>
      <section class="tiles" aria-label={text('measures')}>
        <For each={measures}>{(measure) => <StatTile label={text(measure)} value={null} loading />}</For>
      </section>
      <section class="panel">
        <LineChart level={2} title={text('clicks')} size="large" loading days={[]} series={[]} />
      </section>
      <div class={styles.split}>
        <section class="panel">
          <PositionChart level={2} title={text('positionsTitle')} loading days={[]} counts={[]} />
        </section>
        <section class="panel">
          <ShareBar level={2} title={text('answersTitle')} nameLabel={text('site')} loading parts={[]} />
        </section>
      </div>
    </>
  );
}
