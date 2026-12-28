// SPDX-License-Identifier: Apache-2.0
import { kitTexts } from '@ever-pinler/kit-ui';
import type { Day, Step } from './data/days.ts';
import { type PositionCounts, positionGroups } from './data/position-groups.ts';
import type { Series, Tone } from './data/series.ts';
import type { ChartBase } from './frame/chart-frame.tsx';
import { StackedBars } from './stacked-bars.tsx';

const { text } = kitTexts;

export interface PositionChartProps extends ChartBase {
  days: readonly Day[];
  step?: Step;
  /** The counts of each day, or `null` for a day without a check. */
  counts: readonly (PositionCounts | null)[];
  /** Each day as the whole, which suits a list of keywords that grows. */
  share?: boolean;
}

/** The darkest blue for the best positions. */
const tones: readonly Tone[] = ['step7', 'step6', 'step5', 'step4', 'step3'];

/**
 * Where the keywords of a project stood on each day, in the groups people think in. The best group stands at the foot
 * of each bar, where its growth is easiest to see.
 */
export function PositionChart(props: PositionChartProps) {
  const series = (): Series[] => {
    const groups = positionGroups.map(({ id }, index) => ({
      id,
      label: text(id),
      tone: tones[index],
      values: props.counts.map((counts) => counts?.[id] ?? null),
    }));
    const hasNotFound = props.counts.some((counts) => counts?.notFound !== undefined);
    if (!hasNotFound) return groups;
    const notFound: Series = {
      id: 'notFound',
      label: text('notFound'),
      tone: 'rest',
      values: props.counts.map((counts) => (counts ? (counts.notFound ?? 0) : null)),
    };
    return [...groups, notFound];
  };
  return <StackedBars {...props} series={series()} />;
}
