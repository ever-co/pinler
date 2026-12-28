// SPDX-License-Identifier: Apache-2.0
import { createEffect, createSignal, createUniqueId, Show, untrack } from 'solid-js';
import styles from './audits.module.css';
import { text } from './texts/texts.ts';

export interface AuditDates {
  from?: string;
  to?: string;
}

/** The days of the audits to show, in UTC. Both may stay open; the last may not come before the first. */
export function DateFilter(props: { dates: AuditDates; onApply: (dates: AuditDates) => void }) {
  // The days as typed, kept apart from the address until they are applied, so a refusal does not wipe them.
  const [from, setFrom] = createSignal(untrack(() => props.dates.from ?? ''));
  const [to, setTo] = createSignal(untrack(() => props.dates.to ?? ''));
  const [problem, setProblem] = createSignal('');
  const problemId = createUniqueId();
  // Days that change in the address, as when a saved view is opened, stand in the fields as well.
  createEffect(
    () => `${props.dates.from ?? ''} ${props.dates.to ?? ''}`,
    (days) => {
      const [first = '', last = ''] = days.split(' ');
      setFrom(first);
      setTo(last);
    },
  );
  function apply(event: SubmitEvent) {
    event.preventDefault();
    if (from() && to() && to() < from()) {
      setProblem(text('datesOutOfOrder'));
      return;
    }
    setProblem('');
    props.onApply({ from: from() || undefined, to: to() || undefined });
  }
  return (
    <>
      <form class={styles.filters} aria-label={text('datesLabel')} onSubmit={apply}>
        <label>
          {text('from')}
          <input name="from" type="date" value={from()} onInput={(event) => setFrom(event.currentTarget.value)} />
        </label>
        <label>
          {text('to')}
          <input
            name="to"
            type="date"
            value={to()}
            onInput={(event) => setTo(event.currentTarget.value)}
            aria-invalid={problem() ? 'true' : undefined}
            aria-describedby={problem() ? problemId : undefined}
          />
        </label>
        <button type="submit">{text('applyDates')}</button>
      </form>
      <Show when={problem()}>
        <p id={problemId} class="notice error" role="alert">
          {problem()}
        </p>
      </Show>
    </>
  );
}
