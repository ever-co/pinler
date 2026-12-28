// SPDX-License-Identifier: Apache-2.0
import {
  BarList,
  HeatGrid,
  LineChart,
  PositionChart,
  positions,
  ShareBar,
  shares,
  SparkLine,
  StackedBars,
  StatTile,
} from '@ever-pinler/kit-charts';
import { createSignal } from 'solid-js';
import {
  answerMentions,
  averagePosition,
  clicks,
  clicksBefore,
  clicksByHour,
  competitorMentions,
  dayMarks,
  days,
  hours,
  impressions,
  pages,
  positionCounts,
  secondCompetitor,
  signUps,
  sources,
  totals,
  voice,
  weekdays,
} from './chart-data.ts';
import styles from './charts.module.css';
import { KitGroups, Specimen } from './groups.tsx';

const against = 'the 30 days before';

function Tiles() {
  return (
    <Specimen name="Stat tiles" classes="StatTile: a number, its change against a named period, its trend · .tiles: the row they stand in">
      <div class="tiles">
        <StatTile label="Clicks" value={totals.clicks} before={totals.clicksBefore} against={against} trend={clicks} />
        <StatTile label="Impressions" value={totals.impressions} before={totals.impressions * 1.04} against={against} trend={impressions} slot={1} />
        <StatTile
          label="Average position"
          value={8.4}
          before={10.7}
          against={against}
          change="plain"
          better="down"
          numbers={positions}
          trend={averagePosition}
          ranks
        />
        <StatTile label="Share of answers" value={0.31} before={0.31} against={against} change="plain" numbers={shares} />
        <StatTile label="Named in answers" value={totals.mentions} against={against} />
        <StatTile label="Pages indexed" value={null} />
        <StatTile label="Backlinks" value={undefined} loading />
      </div>
    </Specimen>
  );
}

function Lines() {
  return (
    <Specimen name="Line chart" classes="LineChart: one or several series over days, gaps where nothing was measured">
      <LineChart
        title="Clicks"
        note="From search results, by day, 20 Nov to 19 Dec 2026"
        days={days}
        size="large"
        area
        printTable
        series={[
          { id: 'clicks', label: 'Clicks', values: clicks },
          { id: 'before', label: 'The 30 days before', values: clicksBefore, tone: 'rest' },
        ]}
      />
      <LineChart
        title="Sign-ups"
        note="By day, with what happened on single days"
        days={days}
        marks={dayMarks}
        series={[{ id: 'signups', label: 'Sign-ups', values: signUps }]}
      />
      <LineChart
        title="Named in answers"
        note="Answers that name each site, by day"
        days={days}
        series={[
          { id: 'you', label: 'example.com', values: answerMentions },
          { id: 'northwind', label: 'northwind.test', values: competitorMentions },
          { id: 'contoso', label: 'contoso.test', values: secondCompetitor },
        ]}
      />
      <LineChart
        title="Average position"
        note="Lower is better"
        days={days}
        size="small"
        ranks
        numbers={positions}
        series={[{ id: 'position', label: 'Average position', values: averagePosition }]}
      />
    </Specimen>
  );
}

function Bars() {
  return (
    <Specimen name="Stacked bars and positions" classes="StackedBars, PositionChart: parts of a whole over time">
      <StackedBars title="Visits by source" days={days} series={sources} />
      <StackedBars title="Visits by source, as shares" days={days} series={sources} share size="small" />
      <PositionChart title="Where the keywords stand" note="62 to 86 keywords, checked each morning" days={days} counts={positionCounts} />
    </Specimen>
  );
}

function Lists() {
  return (
    <Specimen name="Bar list and share bar" classes="BarList: a ranking. ShareBar: one whole and its parts">
      <div class={styles.pair}>
        <BarList title="Pages with the most clicks" items={pages} limit={6} nameLabel="Page" />
        <ShareBar title="Share of answers" note="Answers that name a site, 30 days" parts={voice} nameLabel="Site" />
      </div>
    </Specimen>
  );
}

function Grid() {
  return (
    <Specimen name="Heat grid" classes="HeatGrid: when something happens, by weekday and hour">
      <HeatGrid title="Clicks by hour" note="Times in Europe/Sofia" rows={weekdays} columns={hours} values={clicksByHour} unit="clicks" />
    </Specimen>
  );
}

function States() {
  const [updating, setUpdating] = createSignal(false);
  return (
    <Specimen name="States" classes="loading, updating, empty, not enough data yet">
      <div class={styles.pair}>
        <LineChart title="While the first read runs" days={days} size="small" loading series={[]} />
        <LineChart title="Nothing measured" days={days} size="small" series={[{ id: 'none', label: 'Clicks', values: days.map(() => null) }]} />
        <LineChart
          title="One measurement so far"
          days={days}
          size="small"
          series={[{ id: 'one', label: 'Clicks', values: days.map((_day, place) => (place === days.length - 1 ? 14 : null)) }]}
        />
        <LineChart
          title="Another period is read"
          days={days}
          size="small"
          updating={updating()}
          actions={
            <button type="button" class="text-button" onClick={() => setUpdating((now) => !now)}>
              {updating() ? 'Done' : 'Read again'}
            </button>
          }
          series={[{ id: 'clicks', label: 'Clicks', values: clicks }]}
        />
      </div>
      <div class={styles.tiles}>
        <SparkLine label="Clicks" values={clicks} />
        <SparkLine label="Average position" values={averagePosition} ranks slot={3} />
      </div>
    </Specimen>
  );
}

export default function ChartsGroup() {
  return (
    <main id="content" class="content" data-kit-gallery>
      <KitGroups current="/kit/charts" />
      <h1>Charts</h1>
      <p class="muted">Made-up measurements of example.com. Days 30 Nov, 1 Dec and 12 Dec were not measured.</p>
      <Tiles />
      <Lines />
      <Bars />
      <Lists />
      <Grid />
      <States />
    </main>
  );
}
