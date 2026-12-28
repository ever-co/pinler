// SPDX-License-Identifier: Apache-2.0
// The way through a list that comes in parts, for lists that know how long they are.
import styles from './pager.module.css';
import { text } from './texts/texts.ts';

export interface PagerProps {
  label: string;
  offset: number;
  size: number;
  total: number;
  previous: string;
  next: string;
  onMove: (offset: number) => void;
}

export function Pager(props: PagerProps) {
  const last = () => Math.min(props.offset + props.size, props.total);
  return (
    <div class={styles.room}>
      <nav class={`pager ${styles.pager}`} aria-label={props.label}>
        <button type="button" disabled={props.offset === 0} onClick={() => props.onMove(props.offset - props.size)}>
          {props.previous}
        </button>
        <span class={styles.place}>{text('partOf', { from: props.offset + 1, to: last(), total: props.total })}</span>
        <button type="button" disabled={last() >= props.total} onClick={() => props.onMove(props.offset + props.size)}>
          {props.next}
        </button>
      </nav>
    </div>
  );
}
