// SPDX-License-Identifier: Apache-2.0
import type { JSX } from '@solidjs/web';
import styles from './chart.module.css';

export interface ExplorerProps {
  /** The name of the chart, which screen readers say with the place. */
  label: string;
  /** The id of a text that says what else a person can do here. */
  describedBy?: string;
  count: number;
  /** The place shown in the tooltip, or none. */
  active: number | undefined;
  onActive: (place: number | undefined) => void;
  /** Everything the tooltip says about a place, as one sentence. */
  describe: (place: number) => string;
  /** The place under the pointer, from where it stands inside the plot: 0 to 1 from the left, and from the top. */
  placeAt: (fromLeft: number, fromTop: number) => number;
  /** Places that page up and page down go to, in their order, instead of a week further. */
  stops?: readonly number[];
  /** Lets a person pick a range, by dragging or with Shift and the arrows: the first and the last place while they do,
   * and none again when they stop. */
  onRange?: (range: Range | undefined) => void;
  /** The range they picked, once they let go or press Enter. */
  onPicked?: (range: Range) => void;
  children: JSX.Element;
}

/** Two places of a chart, the first not after the last. */
export interface Range {
  first: number;
  last: number;
}

const keySteps: Record<string, number> = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 };
const pageSteps: Record<string, number> = { PageUp: 7, PageDown: -7 };

/**
 * Lets the pointer and the keyboard move along the places of a chart. To a screen reader it is a slider whose value is
 * the sentence of the tooltip, so every value can be heard without seeing the chart.
 */
export function Explorer(props: ExplorerProps) {
  const last = () => props.count - 1;
  const current = () => props.active ?? last();
  const inside = (place: number) => Math.min(last(), Math.max(0, place));

  let began: number | undefined;
  const rangeTo = (place: number): Range | undefined => {
    if (began === undefined || began === place) return undefined;
    return { first: Math.min(began, place), last: Math.max(began, place) };
  };
  function finish(place: number) {
    const range = rangeTo(place);
    began = undefined;
    props.onRange?.(undefined);
    if (range) props.onPicked?.(range);
  }
  function drop() {
    began = undefined;
    props.onRange?.(undefined);
  }

  function blur() {
    drop();
    props.onActive(undefined);
  }

  /** The place a page key leads to: the next stop on its side, or a week further where there are no stops. */
  function pageFrom(place: number, step: number): number {
    const stops = props.stops ?? [];
    if (stops.length === 0) return place + step;
    const next = step > 0 ? stops.find((stop) => stop > place) : stops.findLast((stop) => stop < place);
    return next ?? place;
  }

  function onKeyDown(event: KeyboardEvent) {
    if (props.onPicked && event.key === 'Enter' && began !== undefined) {
      event.preventDefault();
      finish(current());
      return;
    }
    const step = keySteps[event.key];
    const page = pageSteps[event.key];
    const isHome = event.key === 'Home';
    const isEnd = event.key === 'End';
    if (event.key === 'Escape') {
      drop();
      props.onActive(undefined);
      return;
    }
    if (step === undefined && page === undefined && !isHome && !isEnd) return;
    event.preventDefault();
    const to = isHome ? 0 : isEnd ? last() : inside(page === undefined ? current() + (step ?? 0) : pageFrom(current(), page));
    if (props.onPicked) {
      if (!event.shiftKey) drop();
      else began ??= current();
      props.onRange?.(rangeTo(to));
    }
    props.onActive(to);
  }

  function placeOf(event: PointerEvent) {
    const box = (event.currentTarget as HTMLElement).getBoundingClientRect();
    if (box.width === 0 || box.height === 0) return undefined;
    // While a range is dragged the pointer means days, also where it has slipped among the signs below.
    const fromTop = began === undefined ? (event.clientY - box.top) / box.height : 0;
    return inside(props.placeAt((event.clientX - box.left) / box.width, fromTop));
  }

  function point(event: PointerEvent) {
    const place = placeOf(event);
    if (place === undefined) return;
    props.onActive(place);
    if (began !== undefined) props.onRange?.(rangeTo(place));
  }

  function press(event: PointerEvent) {
    point(event);
    // A finger scrolls the page, so only a mouse or a pen drags a range.
    if (!props.onPicked || event.button !== 0 || event.pointerType === 'touch') return;
    began = placeOf(event);
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  }

  function release(event: PointerEvent) {
    const place = placeOf(event);
    if (began !== undefined && place !== undefined) finish(place);
  }

  function leave(event: PointerEvent) {
    const isFocused = document.activeElement === event.currentTarget;
    if (!isFocused) props.onActive(undefined);
  }

  return (
    <div
      class={styles.explorer}
      role="slider"
      tabindex="0"
      aria-label={props.label}
      aria-valuemin="0"
      aria-valuemax={last()}
      aria-valuenow={current()}
      aria-valuetext={props.describe(current())}
      aria-describedby={props.describedBy}
      onKeyDown={onKeyDown}
      onFocus={() => props.onActive(current())}
      onBlur={blur}
      onPointerMove={point}
      onPointerDown={press}
      onPointerUp={release}
      onPointerCancel={drop}
      onPointerLeave={leave}
    >
      {props.children}
    </div>
  );
}
