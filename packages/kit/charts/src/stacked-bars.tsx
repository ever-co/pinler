// SPDX-License-Identifier: Apache-2.0
import { createElementWidth, kitTexts } from '@ever-pinler/kit-ui';
import { createMemo, createSignal, createUniqueId, For, Show } from 'solid-js';
import { type Day, nameOfDay, type Step } from './data/days.ts';
import { axisNumbers, inFull, shares } from './data/numbers.ts';
import { scaleFor } from './data/scale.ts';
import { gapsOf, type Hue, huesOf, isMeasured, measuredPlaces, type Series } from './data/series.ts';
import { type ChartBase, ChartFrame, formatsOf, type TableView } from './frame/chart-frame.tsx';
import styles from './frame/chart.module.css';
import { Explorer } from './frame/explorer.tsx';
import hues from './frame/hues.module.css';
import { Legend } from './frame/legend.tsx';
import { Tip, type TipRow } from './frame/tip.tsx';
import { Gaps, Hatching, type Margins, plotHeights, TimeAxis, ValueAxis, widthOfText } from './plot/parts.tsx';
import { barPath, segmentGap, widestBar } from './plot/shapes.ts';

const { text } = kitTexts;

export interface StackedBarsProps extends ChartBase {
  days: readonly Day[];
  step?: Step;
  /** The layers of each bar, from the one at the foot to the one at the top. */
  series: readonly Series[];
  /** Each bar as the whole, and its layers as parts of it. */
  share?: boolean;
}

interface Segment {
  id: string;
  hue: Hue;
  top: number;
  height: number;
  isLast: boolean;
}

/** Parts of a whole over time: what a count is made of on each day, as layers of one bar. */
export function StackedBars(props: StackedBarsProps) {
  const [measure, width] = createElementWidth();
  const [active, setActive] = createSignal<number>();
  const activePlace = () => {
    const place = active();
    return place === undefined ? undefined : { place };
  };
  const hatchId = createUniqueId();
  const formats = () => formatsOf(props);
  const step = () => props.step ?? 'day';
  const height = () => plotHeights[props.size ?? 'medium'];
  const allHues = createMemo(() => huesOf(props.series));
  const hueOf = (id: string): Hue => allHues().get(id) ?? 'rest';
  const totalAt = (place: number) => props.series.reduce((sum, { values }) => sum + (values[place] ?? 0), 0);
  const partOf = (value: number, place: number) => {
    if (!props.share) return value;
    const total = totalAt(place);
    return total === 0 ? 0 : value / total;
  };
  const totals = createMemo(() => props.days.map((_day, place) => totalAt(place)));
  const style = () => (props.share ? shares : props.numbers);
  const scale = createMemo(() =>
    scaleFor({ values: props.share ? [1] : totals(), height: height() - 32, end: props.share ? 1 : undefined }),
  );
  const tickNames = createMemo(() => axisNumbers(scale().ticks, formats(), style()));
  const margins = createMemo<Margins>(() => ({
    top: 8,
    right: 12,
    bottom: 24,
    left: Math.max(24, ...tickNames().map(widthOfText)) + 12,
  }));
  const right = () => Math.max(margins().left + 1, width() - margins().right);
  const band = () => (right() - margins().left) / Math.max(1, props.days.length);
  const barWidth = () => Math.max(2, Math.min(widestBar, band() * 0.7));
  const xAt = (place: number) => margins().left + band() * (place + 0.5);
  const yAt = (value: number) => margins().top + scale().at(value);
  const bottom = () => height() - margins().bottom;

  const segmentsAt = (place: number): Segment[] => {
    const segments: Segment[] = [];
    let below = 0;
    for (const series of props.series) {
      const value = series.values[place];
      if (!isMeasured(value) || value === 0) continue;
      const part = partOf(value, place);
      const top = yAt(below + part);
      segments.push({ id: series.id, hue: hueOf(series.id), top, height: yAt(below) - top, isLast: false });
      below += part;
    }
    const last = segments.at(-1);
    if (last) last.isLast = true;
    return segments;
  };
  const bars = createMemo(() => props.days.map((_day, place) => ({ place, segments: segmentsAt(place) })));
  // A segment leaves a gap above itself, unless it is the top one.
  const segmentHeight = (segment: Segment) => (segment.isLast ? segment.height : segment.height - segmentGap);
  const segmentTop = (segment: Segment) => (segment.isLast ? segment.top : segment.top + segmentGap);

  const measured = () => measuredPlaces(props.days.length, props.series);
  const gaps = createMemo(() => gapsOf(props.days.length, props.series));
  const valueText = (value: number | null | undefined) => inFull(value, formats(), props.numbers);
  const shareText = (value: number | null | undefined, place: number) => {
    if (!isMeasured(value)) return text('notMeasured');
    if (!props.share) return valueText(value);
    return `${inFull(partOf(value, place), formats(), shares)} (${valueText(value)})`;
  };
  const rowsAt = (place: number): TipRow[] => {
    const rows: TipRow[] = props.series.toReversed().map((series) => ({
      id: series.id,
      label: series.label,
      value: shareText(series.values[place], place),
      hue: hueOf(series.id),
      mark: 'block',
    }));
    return rows;
  };
  const dayName = (place: number) => nameOfDay(props.days[place] ?? '', step(), formats());
  const totalNote = (place: number) => `${text('total')}: ${valueText(totals()[place])}`;
  function describe(place: number) {
    const values = rowsAt(place).map((row) => `${row.label} ${row.value}`);
    return [dayName(place), ...values, totalNote(place)].join('. ');
  }
  const table = (): TableView => ({
    head: [text(step()), ...props.series.map(({ label }) => label), text('total')],
    rows: props.days.map((day, place) => ({
      name: nameOfDay(day, step(), formats()),
      cells: [...props.series.map(({ values }) => valueText(values[place])), valueText(totals()[place])],
    })),
  });

  return (
    <ChartFrame
      {...props}
      needed={props.needed ?? 1}
      measured={measured()}
      table={table}
      legend={
        <Legend
          entries={props.series.toReversed().map(({ id, label }) => ({ id, label, hue: hueOf(id), mark: 'block' }))}
          hasGaps={gaps().length > 0}
        />
      }
    >
      <div ref={measure} class={[styles.box, styles[props.size ?? 'medium']]}>
        <Show when={width() > 0}>
          <Explorer
            label={props.title}
            count={props.days.length}
            active={active()}
            onActive={setActive}
            describe={describe}
            placeAt={(fromLeft) => Math.floor((fromLeft * width() - margins().left) / band())}
          >
            <svg class={styles.plot} viewBox={`0 0 ${width()} ${height()}`} aria-hidden="true">
              <Hatching id={hatchId} />
              <Gaps
                id={hatchId}
                ranges={gaps()}
                from={(place) => xAt(place) - band() / 2}
                to={(place) => xAt(place) + band() / 2}
                top={margins().top}
                height={bottom() - margins().top}
              />
              <ValueAxis ticks={scale().ticks} names={tickNames()} at={yAt} left={margins().left} right={right()} />
              <Show when={activePlace()}>
                {(at) => (
                  <rect class={styles.band} x={xAt(at().place) - band() / 2} y={margins().top} width={band()} height={bottom() - margins().top} />
                )}
              </Show>
              <For each={bars()}>
                {(bar) => (
                  <For each={bar.segments}>
                    {(segment) => (
                      <path
                        class={[hues[segment.hue], hues.fill]}
                        d={barPath(xAt(bar.place) - barWidth() / 2, segmentTop(segment), barWidth(), segmentHeight(segment), segment.isLast)}
                      />
                    )}
                  </For>
                )}
              </For>
              <line class={styles.axis} x1={margins().left} x2={right()} y1={yAt(0)} y2={yAt(0)} />
              <TimeAxis
                days={props.days}
                step={step()}
                formats={formats()}
                at={xAt}
                left={margins().left}
                right={right()}
                y={bottom() + 8}
              />
              <Show when={activePlace()}>
                {(at) => (
                  <Tip
                    x={xAt(at().place) + band() / 2}
                    top={margins().top}
                    height={bottom() - margins().top}
                    edge={width()}
                    title={dayName(at().place)}
                    rows={rowsAt(at().place)}
                    note={totalNote(at().place)}
                  />
                )}
              </Show>
            </svg>
          </Explorer>
        </Show>
      </div>
    </ChartFrame>
  );
}
