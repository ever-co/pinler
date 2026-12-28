// SPDX-License-Identifier: Apache-2.0
import { createElementWidth, kitTexts } from '@ever-pinler/kit-ui';
import { area, curveMonotoneX, line } from 'd3-shape';
import { createMemo, createSignal, createUniqueId, For, Show } from 'solid-js';
import { type DayMark, markedPlaceNear, marksOn, signsOf } from './data/day-marks.ts';
import { type Day, nameOfDay, type Step } from './data/days.ts';
import { axisNumbers, inFull } from './data/numbers.ts';
import { scaleFor } from './data/scale.ts';
import { gapsOf, type Hue, huesOf, isMeasured, lonePlaces, measuredPlaces, type Series, type Value } from './data/series.ts';
import { type ChartBase, ChartFrame, formatsOf, type TableView } from './frame/chart-frame.tsx';
import styles from './frame/chart.module.css';
import { Explorer, type Range } from './frame/explorer.tsx';
import hues from './frame/hues.module.css';
import { Legend, type LegendEntry } from './frame/legend.tsx';
import { Tip, type TipRow } from './frame/tip.tsx';
import { laneHeight, MarkKeys, MarkWords, Signs, signsApart, wordsOf } from './plot/marks.tsx';
import { Gaps, Hatching, type Margins, plotHeights, TimeAxis, ValueAxis, widthOfText } from './plot/parts.tsx';

const { text } = kitTexts;

export interface LineChartProps extends ChartBase {
  /** Every place of the axis, also those nobody measured: `daysOf(span)`. */
  days: readonly Day[];
  step?: Step;
  series: readonly Series[];
  /** A light wash under each line, for one amount over time. */
  area?: boolean;
  /** Positions: 1 at the top, and lower is better. */
  ranks?: boolean;
  /** Where the axis ends, when that is known, as 1 for a share. */
  end?: number;
  /** Lets the axis begin near the values instead of at 0. Never with `area`. */
  close?: boolean;
  /** Lets a person drag over some days to see only those; it gets the first and the last. */
  onZoom?: (first: Day, last: Day) => void;
  /** What happened on single days, as small signs under the plot. Those too close to be told apart are one with a number. */
  marks?: readonly DayMark[];
}

/** Names at the ends of the lines, when there are few and they do not touch. */
const mostEndNames = 4;
const endNameRoom = 112;
const endNameHeight = 16;

interface Drawn {
  series: Series;
  hue: Hue;
}

function endPlace(values: readonly Value[]): number | undefined {
  for (let place = values.length - 1; place >= 0; place -= 1) if (isMeasured(values[place])) return place;
  return undefined;
}

/** Trends over days, weeks or months: one or several lines, gaps where nothing was measured. */
export function LineChart(props: LineChartProps) {
  const [measure, width] = createElementWidth();
  const [hidden, setHidden] = createSignal<ReadonlySet<string>>(new Set());
  const [active, setActive] = createSignal<number>();
  const [range, setRange] = createSignal<Range>();
  // A place is a number, and 0 is a place too, so `Show` gets it wrapped.
  const activePlace = () => {
    const place = active();
    return place === undefined ? undefined : { place };
  };
  const hatchId = createUniqueId();
  const pickId = createUniqueId();
  const hintId = createUniqueId();
  const formats = () => formatsOf(props);
  const step = () => props.step ?? 'day';
  const height = () => plotHeights[props.size ?? 'medium'];
  const marks = createMemo(() => marksOn(props.days, step(), props.marks ?? []));
  const hasMarks = () => marks().size > 0;
  const lane = () => (hasMarks() ? laneHeight : 0);
  const allHues = createMemo(() => huesOf(props.series));
  const hueOf = (id: string): Hue => allHues().get(id) ?? 'rest';
  const shown = createMemo(() => props.series.filter(({ id }) => !hidden().has(id)));
  // The series that matters is drawn last, on top of the grey ones.
  const drawn = createMemo<Drawn[]>(() => {
    const ordered = [...shown()].sort((one, other) => Number(other.tone === 'rest') - Number(one.tone === 'rest'));
    return ordered.map((series) => ({ series, hue: hueOf(series.id) }));
  });
  const named = createMemo(() => props.series.filter((series) => series.tone !== 'rest'));
  const scale = createMemo(() =>
    scaleFor({
      values: shown().flatMap(({ values }) => values),
      height: height() - 32 - lane(),
      ranks: props.ranks,
      end: props.end,
      close: props.close === true && props.area !== true,
    }),
  );
  const tickNames = createMemo(() => axisNumbers(scale().ticks, formats(), props.numbers));
  const hasEndNames = createMemo(() => {
    const lines = named().filter(({ id }) => !hidden().has(id));
    return lines.length > 1 && lines.length <= mostEndNames && width() >= 560;
  });
  const margins = createMemo<Margins>(() => ({
    top: 8,
    right: hasEndNames() ? endNameRoom : 12,
    bottom: 24 + lane(),
    left: Math.max(24, ...tickNames().map(widthOfText)) + 12,
  }));
  const right = () => Math.max(margins().left + 1, width() - margins().right);
  const plotWidth = () => right() - margins().left;
  const bottom = () => height() - margins().bottom;
  const stepWidth = () => plotWidth() / Math.max(1, props.days.length - 1);
  const xAt = (place: number) => {
    if (props.days.length === 1) return margins().left + plotWidth() / 2;
    return margins().left + place * stepWidth();
  };
  const yAt = (value: number) => margins().top + scale().at(value);
  // A close axis begins near the values, so 0 can lie outside the plot: the axis line stays on its edge.
  const baseline = () => {
    const at = yAt(props.ranks ? Math.max(...scale().ticks) : 0);
    return Math.min(bottom(), Math.max(margins().top, at));
  };

  const linePath = (values: readonly Value[]) =>
    line<Value>()
      .defined(isMeasured)
      .x((_value, place) => xAt(place))
      .y((value) => yAt(value ?? 0))
      .curve(curveMonotoneX)(values) ?? '';
  const areaPath = (values: readonly Value[]) =>
    area<Value>()
      .defined(isMeasured)
      .x((_value, place) => xAt(place))
      .y0(bottom())
      .y1((value) => yAt(value ?? 0))
      .curve(curveMonotoneX)(values) ?? '';

  const measured = () => measuredPlaces(props.days.length, props.series);
  // The period before has days of its own, so a day of this period nobody measured stays a gap beside it.
  const gaps = createMemo(() => {
    const own = shown().filter(({ tone }) => tone !== 'rest');
    return gapsOf(props.days.length, own.length > 0 ? own : shown());
  });
  const signs = createMemo(() => signsOf(marks(), xAt, signsApart));
  function placeAt(fromLeft: number, fromTop: number): number {
    const x = fromLeft * width();
    // Among the signs the pointer means one of them, also when it stands a few days beside it.
    const isInLane = hasMarks() && fromTop * height() > bottom();
    const marked = isInLane ? markedPlaceNear(marks().keys(), xAt, x, signsApart) : undefined;
    return marked ?? Math.round((x - margins().left) / stepWidth());
  }
  const halfStep = () => (props.days.length > 1 ? stepWidth() / 2 : 8);

  const legend = (): LegendEntry[] =>
    props.series.map((series) => ({
      id: series.id,
      label: series.label,
      hue: hueOf(series.id),
      mark: 'line',
      dashed: series.tone === 'rest',
    }));
  const canHide = () => props.series.length > 1;
  function toggle(id: string) {
    setHidden((before) => {
      const after = new Set(before);
      if (after.has(id)) after.delete(id);
      else after.add(id);
      // One line always stays, or the chart would say nothing at all.
      if (after.size === props.series.length) return before;
      return after;
    });
  }

  const valueText = (value: Value | undefined) => inFull(value, formats(), props.numbers);
  const rowsAt = (place: number): TipRow[] =>
    drawn()
      .toReversed()
      .map(({ series, hue }) => ({
        id: series.id,
        label: series.label,
        value: isMeasured(series.values[place]) ? valueText(series.values[place]) : text('notMeasured'),
        hue,
        mark: 'line',
        dashed: series.tone === 'rest',
      }));
  const wordsAt = (place: number) => (marks().get(place) ?? []).map((mark) => wordsOf(mark, step(), formats()));
  /** What the keys do here, for a screen reader: the days with a mark, and the picking of a range. */
  const hints = () => [hasMarks() ? hintId : undefined, props.onZoom ? pickId : undefined].filter((id) => id !== undefined).join(' ') || undefined;
  const dayName = (place: number) => nameOfDay(props.days[place] ?? '', step(), formats());
  function describe(place: number) {
    const values = rowsAt(place).map((row) => `${row.label} ${row.value}`);
    return [dayName(place), ...values, ...wordsAt(place)].join('. ');
  }
  const table = (): TableView => ({
    head: [text(step()), ...props.series.map(({ label }) => label)],
    words: hasMarks() ? text('whatHappened') : undefined,
    rows: props.days.map((day, place) => ({
      name: nameOfDay(day, step(), formats()),
      cells: props.series.map(({ values }) => valueText(values[place])),
      words: wordsAt(place).join('; '),
    })),
  });

  const endNames = createMemo(() => {
    if (!hasEndNames()) return [];
    const placed: { id: string; label: string; y: number; hue: Hue }[] = [];
    for (const series of named()) {
      if (hidden().has(series.id)) continue;
      const place = endPlace(series.values);
      if (place === undefined) continue;
      placed.push({ id: series.id, label: series.label, y: yAt(series.values[place] ?? 0), hue: hueOf(series.id) });
    }
    placed.sort((one, other) => one.y - other.y);
    // Names that would touch stay in the legend only.
    const touch = placed.some((name, index) => index > 0 && name.y - (placed[index - 1]?.y ?? 0) < endNameHeight);
    return touch ? [] : placed;
  });

  return (
    <ChartFrame
      {...props}
      needed={props.needed ?? 2}
      measured={measured()}
      table={table}
      legend={
        <Show when={props.series.length > 1 || hasMarks()}>
          <Legend
            entries={props.series.length > 1 ? legend() : []}
            shown={(id) => !hidden().has(id)}
            onToggle={canHide() ? toggle : undefined}
            hasGaps={gaps().length > 0}
          >
            <MarkKeys marks={[...marks().values()].flat()} />
          </Legend>
        </Show>
      }
    >
      <div ref={measure} class={[styles.box, styles[props.size ?? 'medium']]}>
        <Show when={width() > 0}>
          <Explorer
            label={props.title}
            describedBy={hints()}
            count={props.days.length}
            active={active()}
            onActive={setActive}
            describe={describe}
            onRange={setRange}
            onPicked={
              props.onZoom
                ? ({ first, last }) => {
                    const [from, to] = [props.days[first], props.days[last]];
                    if (from && to) props.onZoom?.(from, to);
                  }
                : undefined
            }
            placeAt={placeAt}
            stops={hasMarks() ? [...marks().keys()] : undefined}
          >
            <svg class={styles.plot} viewBox={`0 0 ${width()} ${height()}`} aria-hidden="true">
              <Hatching id={hatchId} />
              <Gaps
                id={hatchId}
                ranges={gaps()}
                from={(place) => Math.max(margins().left, xAt(place) - halfStep())}
                to={(place) => Math.min(right(), xAt(place) + halfStep())}
                top={margins().top}
                height={bottom() - margins().top}
              />
              <ValueAxis ticks={scale().ticks} names={tickNames()} at={yAt} left={margins().left} right={right()} />
              <line class={styles.axis} x1={margins().left} x2={right()} y1={baseline()} y2={baseline()} />
              <TimeAxis
                days={props.days}
                step={step()}
                formats={formats()}
                at={xAt}
                left={margins().left}
                right={right()}
                y={bottom() + lane() + 8}
              />
              <Signs signs={signs()} y={bottom() + lane() / 2 + 2} active={active()} />
              <For each={drawn()}>
                {(entry) => (
                  <g class={hues[entry.hue]}>
                    <Show when={props.area && entry.series.tone !== 'rest'}>
                      <path class={hues.wash} d={areaPath(entry.series.values)} />
                    </Show>
                    <path
                      class={[hues.stroke, entry.series.tone === 'rest' ? hues.dashed : undefined]}
                      d={linePath(entry.series.values)}
                    />
                    <For each={lonePlaces(entry.series.values)}>
                      {(place) => <circle class={hues.dot} cx={xAt(place)} cy={yAt(entry.series.values[place] ?? 0)} r="4" />}
                    </For>
                  </g>
                )}
              </For>
              <For each={endNames()}>
                {(name) => (
                  <text class={styles.endLabel} x={right() + 8} y={name.y} dominant-baseline="middle">
                    {name.label}
                  </text>
                )}
              </For>
              <Show when={range()}>
                {(picked) => (
                  <rect class={styles.range} x={xAt(picked().first)} width={xAt(picked().last) - xAt(picked().first)} y={margins().top} height={bottom() - margins().top} />
                )}
              </Show>
              <Show when={activePlace()}>
                {(at) => (
                  <g>
                    <line class={styles.cross} x1={xAt(at().place)} x2={xAt(at().place)} y1={margins().top} y2={bottom()} />
                    <For each={drawn()}>
                      {(entry) => (
                        <Show when={isMeasured(entry.series.values[at().place])}>
                          <circle
                            class={[hues[entry.hue], hues.dot]}
                            cx={xAt(at().place)}
                            cy={yAt(entry.series.values[at().place] ?? 0)}
                            r="4"
                          />
                        </Show>
                      )}
                    </For>
                    <Tip
                      x={xAt(at().place)}
                      top={margins().top}
                      height={bottom() - margins().top}
                      edge={width()}
                      title={dayName(at().place)}
                      rows={rowsAt(at().place)}
                    >
                      <Show when={wordsAt(at().place).length > 0}>
                        <MarkWords words={wordsAt(at().place)} />
                      </Show>
                    </Tip>
                  </g>
                )}
              </Show>
            </svg>
          </Explorer>
          <Show when={hasMarks()}>
            <p id={hintId} class={styles.hidden}>
              {text('marksByKeys')}
            </p>
          </Show>
        </Show>
      </div>
      <Show when={props.onZoom}>
        <p id={pickId} class={styles.pick}>{text('pickDays')}</p>
      </Show>
    </ChartFrame>
  );
}
