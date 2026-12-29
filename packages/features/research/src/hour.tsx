// SPDX-License-Identifier: Apache-2.0
/** The hour a check repeats at, and the day of the week, on the clock of the project. */
import { ErrorMessage, Field, NativeSelect } from '@ever-pinler/kit-ui';
import { getProjectTimeZone, type ScheduleTime, setProjectTimeZone, type Weekday } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, Show } from 'solid-js';
import { isWholeDays, isWholeWeeks } from './intervals.ts';
import styles from './research.module.css';
import { text } from './texts/texts.ts';

const weekdays: readonly Weekday[] = ['monday', 'tuesday', 'wednesday', 'thursday', 'friday', 'saturday', 'sunday'];

/** What a person picks beside the interval. Without an hour the check repeats from the moment its schedule is made. */
export function chosenHour(interval: () => string) {
  const [time, setTime] = createSignal('');
  const [weekday, setWeekday] = createSignal<Weekday>('monday');
  const isOffered = () => isWholeDays(Number(interval()));
  const hasDay = () => time() !== '' && isWholeWeeks(Number(interval()));
  /** The part of a request that says it. */
  const asked = (): { at?: ScheduleTime } => {
    if (!isOffered() || time() === '') return {};
    return { at: hasDay() ? { time: time(), weekday: weekday() } : { time: time() } };
  };
  return { time, setTime, weekday, setWeekday, isOffered, hasDay, asked };
}

type ChosenHour = ReturnType<typeof chosenHour>;

/** Which clock the hour is read on. A person whose own clock is another one can choose theirs for the project. */
function ClockNote(props: { project: string }) {
  const cache = useCache();
  const key = () => ['research', 'time-zone', props.project];
  const zone = query(() => ({ key: key(), read: (signal) => getProjectTimeZone({ path: { id: props.project }, signal }) }));
  const own = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const choose = mutation({
    run: () => setProjectTimeZone({ path: { id: props.project }, body: { timeZone: own } }),
    onDone: () => cache.invalidate(key()),
  });
  // A place has a slash in its name. The clock of a server, such as UTC, is nobody's own.
  const isAnother = () => own.includes('/') && !own.startsWith('Etc/') && zone.data()?.timeZone !== own && !choose.succeeded();
  return (
    <>
      <Show when={zone.data()}>
        {(found) => (
          <p class={styles.muted} role="status">
            {found().isChosen ? text('clockOf', { zone: found().timeZone }) : text('clockUnchosen')}
          </p>
        )}
      </Show>
      <Show when={zone.data() && isAnother()}>
        <button type="button" class="text-button" disabled={choose.working()} onClick={() => choose.start()}>
          {text('useOwnClock', { zone: own })}
        </button>
      </Show>
      <ErrorMessage error={zone.error() ?? choose.error()} />
    </>
  );
}

/** The fields under the interval. An interval of hours has none. */
export function HourFields(props: { hour: ChosenHour; project: string }) {
  const pickDay = (value: string) => {
    const day = weekdays.find((known) => known === value);
    if (day) props.hour.setWeekday(day);
  };
  return (
    <Show when={props.hour.isOffered()}>
      <Field label={text('atHour')} note={text('optional')} help={text('atHourHint')}>
        {(control) => (
          <input
            id={control.id}
            type="time"
            aria-describedby={control.describedBy}
            value={props.hour.time()}
            onInput={(event) => props.hour.setTime(event.currentTarget.value)}
          />
        )}
      </Field>
      <Show when={props.hour.hasDay()}>
        <Field label={text('onDay')}>
          {(control) => (
            <NativeSelect
              id={control.id}
              value={props.hour.weekday()}
              choices={weekdays.map((day) => ({ value: day, label: text(`weekday.${day}`) }))}
              onPick={pickDay}
            />
          )}
        </Field>
      </Show>
      <Show when={props.hour.time() !== ''}>
        <ClockNote project={props.project} />
      </Show>
    </Show>
  );
}
