// SPDX-License-Identifier: Apache-2.0
// The six things every part of Pinler talks about, and what their row, card and head have in common.
import type { JSX } from '@solidjs/web';
import { For, Show } from 'solid-js';
import { Icon, type IconName } from '../icon.tsx';
import { text } from '../texts/texts.ts';
import { Link } from './links.tsx';
import styles from './record.module.css';

export const recordKinds = ['person', 'company', 'message', 'campaign', 'source', 'result'] as const;
export type RecordKind = (typeof recordKinds)[number];

/** A fact another part of Pinler knows about the record. It stands in a place of its own beside the record. */
export interface RecordFact {
  label: string;
  value: JSX.Element;
  /** Where the fact comes from, and when. */
  from?: string;
}

/** What each kind is never shown without. The types refuse a record that leaves it out. */
interface Always {
  /** What may be sent to the person, and where the person comes from. */
  person: { maySend: string; origin: string };
  /** The approval, or the words that there is none. */
  message: { approval: string };
  /** What should happen, how often and by when. */
  campaign: { goal: string };
  /** When and how it was read. */
  source: { read: string };
  /** The number with what it counts from, as "12" and "of 214 people". Null where nothing was measured, which is not 0. */
  result: { value: string | null; base: string };
}

interface Shared {
  name: string;
  /** The page of the record. */
  href?: string;
  /** One line that tells it from another of the same name, such as the company and the address of a person. */
  about?: string;
  /** Where it stands, as a `Status`. */
  state?: JSX.Element;
  /** The one thing to do with it. */
  action?: JSX.Element;
  /** Three at most in a row or on a card. Without any, the record takes their place. */
  facts?: readonly RecordFact[];
}

/** For a company each fact names its source. */
type OfCompany = Omit<Shared, 'facts'> & { kind: 'company'; facts?: readonly Required<RecordFact>[] };

export type RecordProps =
  | OfCompany
  | { [Kind in keyof Always]: Shared & { kind: Kind; always: Always[Kind] } }[keyof Always];

/** A person and a company have the first letters of their name. The other kinds have a mark each. */
const icons: Readonly<Record<Exclude<RecordKind, 'person' | 'company'>, IconName>> = {
  message: 'message-square',
  campaign: 'megaphone',
  source: 'book-open',
  result: 'chart-line',
};

export function firstLetters(name: string): string {
  const words = name.split(/\s+/u).filter((word) => /^[\p{L}\p{N}]/u.test(word));
  const chosen = words.length > 1 ? [words[0], words.at(-1)] : words;
  return chosen.map((word) => Array.from(word ?? '')[0]?.toLocaleUpperCase() ?? '').join('');
}

export function Mark(props: { record: RecordProps }) {
  return (
    <span class={props.record.kind === 'person' ? `${styles.mark} ${styles.round}` : styles.mark} aria-hidden="true">
      {props.record.kind === 'person' || props.record.kind === 'company' ? (
        firstLetters(props.record.name)
      ) : (
        <Icon name={icons[props.record.kind]} />
      )}
    </span>
  );
}

export function Name(props: { record: RecordProps }) {
  return (
    <Show when={props.record.href} fallback={<span class={styles.name}>{props.record.name}</span>}>
      {(href) => (
        <Link class={`row-title ${styles.name}`} href={href()}>
          {props.record.name}
        </Link>
      )}
    </Show>
  );
}

/** What a person must not miss about the record. */
function ruleOf(record: RecordProps): string | undefined {
  switch (record.kind) {
    case 'person':
      return record.always.maySend;
    case 'message':
      return record.always.approval;
    case 'campaign':
      return record.always.goal;
    default:
      return undefined;
  }
}

/** Where the record itself comes from. */
function originOf(record: RecordProps): string | undefined {
  switch (record.kind) {
    case 'person':
      return record.always.origin;
    case 'source':
      return record.always.read;
    default:
      return undefined;
  }
}

/** The lines under the name. */
export function Lines(props: { record: RecordProps }) {
  const result = () => (props.record.kind === 'result' ? props.record.always : undefined);
  return (
    <>
      <Show when={props.record.about}>{(about) => <p class={styles.about}>{about()}</p>}</Show>
      <Show when={result()}>
        {(counted) => (
          <p class={styles.result}>
            <strong>{counted().value ?? text('notMeasured')}</strong> {counted().value === null ? '' : counted().base}
          </p>
        )}
      </Show>
      <Show when={ruleOf(props.record)}>{(rule) => <p class={styles.rule}>{rule()}</p>}</Show>
      <Show when={originOf(props.record)}>{(origin) => <p class={styles.origin}>{origin()}</p>}</Show>
    </>
  );
}

export function Facts(props: { record: RecordProps; class: string | undefined }) {
  return (
    <Show when={props.record.facts?.length}>
      <dl class={props.class}>
        <For each={props.record.facts}>
          {(fact) => (
            <div>
              <dt>{fact.label}</dt>
              <dd>
                {fact.value}
                <Show when={fact.from}>{(from) => <small>{from()}</small>}</Show>
              </dd>
            </div>
          )}
        </For>
      </dl>
    </Show>
  );
}
