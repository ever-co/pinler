// SPDX-License-Identifier: Apache-2.0
// What waits for a person: one decision in a row, with one button, and beside it what they can do in place of deciding.
import type { JSX } from '@solidjs/web';
import { createSignal, createUniqueId, Show } from 'solid-js';
import { Icon, type IconName } from '../icon.tsx';
import { Menu } from '../primitives/menu.tsx';
import { text } from '../texts/texts.ts';
import { GiveTurn } from './give-turn.tsx';
import { Link } from './links.tsx';
import { declareRow, type RowKeys } from './row-keys.ts';
import styles from './turn-row.module.css';

/** A member of the workspace who may decide the same thing. */
export interface TurnPerson {
  id: string;
  name: string;
}

export type LaterDay = 'tomorrow' | 'next_week';

/** The one button of a row: it leads to the place of the decision, or decides here. */
export type TurnAction = { label: string } & ({ href: string } | { onAct: () => void; isBusy?: boolean });

/** What a person can do in place of deciding now. */
export interface TurnChoices {
  /** Whom the row can be given to. Without anybody the menu does not offer it. */
  people: readonly TurnPerson[];
  onPutOff: (until: LaterDay) => void;
  onGive: (person: string) => void;
  onNotNeeded: () => void;
}

export interface TurnProps {
  icon: IconName;
  /** What waits, in one sentence with the name of who or what. */
  sentence: string;
  /** The part of Pinler it comes from. */
  part: string;
  /** Since when it waits, or until when it can. */
  when?: string;
  /** Whom somebody gave it to. */
  givenTo?: string;
  action: TurnAction;
  choices?: TurnChoices;
}

/** The rows of one list, in the order of the server. */
export function TurnList(props: { label: string; children: JSX.Element }) {
  return (
    <div class={styles.room}>
      <ul class={styles.list} aria-label={props.label}>
        {props.children}
      </ul>
    </div>
  );
}

function Words(props: { id: string; sentence: string; facts: readonly (string | undefined)[] }) {
  return (
    <div class={styles.words}>
      <p id={props.id} class={styles.sentence}>
        {props.sentence}
      </p>
      <p class={styles.facts}>{props.facts.filter(Boolean).join(' · ')}</p>
    </div>
  );
}

function ActionButton(props: { action: TurnAction; describedBy: string }) {
  const address = () => ('href' in props.action ? props.action.href : undefined);
  const isBusy = () => 'isBusy' in props.action && props.action.isBusy === true;
  function act() {
    if ('onAct' in props.action) props.action.onAct();
  }
  return (
    <Show
      when={address()}
      fallback={
        <button type="button" aria-describedby={props.describedBy} disabled={isBusy()} onClick={act}>
          {props.action.label}
        </button>
      }
    >
      {(href) => (
        <Link class="button-link" href={href()} aria-describedby={props.describedBy}>
          {props.action.label}
        </Link>
      )}
    </Show>
  );
}

function OtherChoices(props: { sentence: string; choices: TurnChoices }) {
  const [isGiving, setGiving] = createSignal(false);
  const entries = () => [
    { id: 'tomorrow', label: text('tomorrow'), onSelect: () => props.choices.onPutOff('tomorrow') },
    { id: 'next_week', label: text('nextWeek'), onSelect: () => props.choices.onPutOff('next_week') },
    ...(props.choices.people.length > 0 ? [{ id: 'give', label: text('giveTo'), opensDialog: true, onSelect: () => setGiving(true) }] : []),
    { id: 'not_needed', label: text('notNeeded'), onSelect: () => props.choices.onNotNeeded() },
  ];
  return (
    <>
      <Menu
        label={text('moreFor', { sentence: props.sentence })}
        trigger={
          <>
            {text('moreChoices')}
            <Icon name="chevron-right" class={styles.chevron} />
          </>
        }
        triggerClass={styles.more}
        placement="bottom-end"
        entries={entries()}
      />
      <GiveTurn
        open={isGiving()}
        sentence={props.sentence}
        people={props.choices.people}
        onGive={(person) => {
          setGiving(false);
          props.choices.onGive(person);
        }}
        onClose={() => setGiving(false)}
      />
    </>
  );
}

/** One decision that waits. */
export function TurnRow(props: TurnProps) {
  const id = createUniqueId();
  const givenTo = () => props.givenTo && text('givenTo', { name: props.givenTo });
  const keys = (): RowKeys => {
    const { choices } = props;
    if (!choices) return {};
    return { close: () => choices.onNotNeeded(), putOff: () => choices.onPutOff('tomorrow') };
  };
  return (
    <li ref={(row) => declareRow(row, keys)} class={styles.row} aria-labelledby={id}>
      <Icon name={props.icon} class={styles.icon} />
      <Words id={id} sentence={props.sentence} facts={[props.part, props.when, givenTo()]} />
      <div class={styles.actions}>
        <ActionButton action={props.action} describedBy={id} />
        <Show when={props.choices}>{(choices) => <OtherChoices sentence={props.sentence} choices={choices()} />}</Show>
      </div>
    </li>
  );
}

/** A decision that was made, with who made it. Nothing is left to do in it. */
export function DoneTurn(props: { sentence: string; part: string; how: string }) {
  return (
    <li class={styles.row} data-done>
      <Icon name="check" class={styles.icon} />
      <Words id={createUniqueId()} sentence={props.sentence} facts={[props.how, props.part]} />
    </li>
  );
}
