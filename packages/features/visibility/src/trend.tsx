// SPDX-License-Identifier: Apache-2.0
import { type DayMark, LineChart, positions, shares, wholeNumbers } from '@ever-pinler/kit-charts';
import { ErrorMessage, NativeSelect } from '@ever-pinler/kit-ui';
import { getVisibilityTrend, type Measure } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { useSearchParams } from '@solidjs/router';
import type { createFilters } from './filters.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const measures: readonly Measure[] = ['visibility', 'shareOfVoice', 'position', 'tone'];

/** The last day of a week by its Monday, so a zoom out of weekly points keeps the whole last week. */
const sundayOf = (monday: string) => new Date(Date.parse(monday) + 6 * 86_400_000).toISOString().slice(0, 10);

/** One measure of the brand and its four closest competitors over the period. The measure is kept in the address. */
export function Trend(props: { project: string; asked: ReturnType<ReturnType<typeof createFilters>['asked']>; onZoom: (from: string, to: string) => void }) {
  const [search, setSearch] = useSearchParams<{ measure?: string }>();
  const measure = (): Measure => measures.find((one) => one === search.measure) ?? 'visibility';
  const trend = query(() => ({
    key: ['visibility', 'trend', props.project, measure(), props.asked],
    read: (signal) => getVisibilityTrend({ path: { id: props.project }, query: { ...props.asked, measure: measure() }, signal }),
    keepPrevious: true,
  }));
  const shownMeasure = () => trend.data()?.measure ?? measure();
  const isShare = () => shownMeasure() === 'visibility' || shownMeasure() === 'shareOfVoice';
  const kept = () => (trend.data()?.points ?? []).filter((point) => point.keptPairs > 0).length;
  const changes = (): DayMark[] =>
    (trend.data()?.points ?? []).flatMap(({ day, changed }) => changed.map((one) => ({ id: `${day}.${one}`, day, words: text(`changed.${one}`) })));
  const note = () => {
    const what = text(`trendNote.${shownMeasure()}`);
    const step = trend.data()?.step === 'week' ? text('pointAWeek') : text('pointADay');
    const carried = kept() > 0 ? ` ${text('keptNote', { count: kept(), points: String(kept()) })}` : '';
    const marked = changes().length > 0 ? ` ${text('changedNote')}` : '';
    return `${what} ${step}${carried}${marked}`;
  };
  return (
    <section class="panel">
      <ErrorMessage error={trend.error()} />
      <LineChart
        level={2}
        title={text(`measure.${shownMeasure()}`)}
        note={note()}
        size="large"
        printTable
        loading={!trend.data() && !trend.error()}
        updating={trend.previous()}
        step={trend.data()?.step === 'week' ? 'week' : 'day'}
        days={(trend.data()?.points ?? []).map((point) => point.day)}
        series={(trend.data()?.companies ?? []).map((company) => ({ id: company.id, label: company.name, values: company.values.map((value) => value ?? null) }))}
        marks={changes()}
        numbers={isShare() ? shares : shownMeasure() === 'position' ? positions : wholeNumbers}
        end={isShare() ? 1 : shownMeasure() === 'tone' ? 100 : undefined}
        ranks={shownMeasure() === 'position'}
        onZoom={(first, last) => props.onZoom(first, trend.data()?.step === 'week' ? sundayOf(last) : last)}
        actions={
          <label class={styles.chartChoice}>
            {text('trendShows')}
            <NativeSelect
              value={measure()}
              choices={measures.map((value) => ({ value, label: text(`measure.${value}`) }))}
              onPick={(value) => setSearch({ measure: value === 'visibility' ? undefined : value }, { scroll: false })}
            />
          </label>
        }
      />
    </section>
  );
}
