// SPDX-License-Identifier: Apache-2.0
import { createMayChange } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Field, Switch } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { getPeopleSearch, getToolBudget, setPeopleSearch, setToolBudget, type ToolboxBudget, type ToolboxLimit, type ToolboxPeopleSearch } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { timeOf, usdOf } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './toolbox.module.css';

const workspace = 'workspace';
const purposeLength = { shortest: 10, longest: 500 };

function problemOf(error: unknown, path: string) {
  if (!(error instanceof ApiError)) return undefined;
  return error.problems.find((problem) => problem.path === path)?.message;
}

/** A limit in dollars, or that there is none. */
function limitOf(usd: number | null | undefined) {
  return usd === null || usd === undefined ? text('noLimit') : usdOf(usd);
}

/** A limit as typed: empty is no limit. */
function usdField(form: FormData, name: string): number | null {
  const given = String(form.get(name) ?? '').trim();
  return given === '' ? null : Number(given);
}

function Spent(props: { budget: ToolboxBudget; limit: ToolboxLimit | undefined }) {
  return (
    <dl class={styles.tiles}>
      <div>
        <dt>{text('spentToday')}</dt>
        <dd class={styles.figure}>{usdOf(props.budget.spentTodayUsd)}</dd>
        <dd class={styles.meta}>{text('ofLimit', { limit: limitOf(props.limit?.dayUsd) })}</dd>
      </div>
      <div>
        <dt>{text('spentThisMonth')}</dt>
        <dd class={styles.figure}>{usdOf(props.budget.spentThisMonthUsd)}</dd>
        <dd class={styles.meta}>{text('ofLimit', { limit: limitOf(props.limit?.monthUsd) })}</dd>
      </div>
    </dl>
  );
}

function Budget(props: { budget: ToolboxBudget; isOwner: boolean }) {
  const cache = useCache();
  const [told, setTold] = createSignal<string>();
  const limit = () => props.budget.limits.find(({ holder }) => holder === workspace);
  const keyLimits = () => props.budget.limits.filter(({ holder }) => holder !== workspace);
  const save = mutation({
    run: (change: { dayUsd: number | null; monthUsd: number | null }) => setToolBudget({ body: change }),
    onDone: (budget: ToolboxBudget) => {
      cache.write(['toolbox', 'budget'], budget);
      setTold(text('budgetSaved'));
    },
  });
  function submit(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    save.start({ dayUsd: usdField(form, 'dayUsd'), monthUsd: usdField(form, 'monthUsd') });
  }
  return (
    <section class="panel" aria-labelledby="budget-title">
      <h2 class={styles.heading} id="budget-title">
        {text('budget')}
      </h2>
      <p class={styles.muted}>{text('budgetNote')}</p>
      <Spent budget={props.budget} limit={limit()} />
      <Show when={props.isOwner} fallback={<p class={styles.muted}>{text('ownersBudget')}</p>}>
        <form class={styles.form} onSubmit={submit} onInput={() => setTold(undefined)}>
          <div class={styles.pair}>
            <Field label={text('dayLimit')} note={text('optional')} problem={problemOf(save.error(), 'dayUsd')}>
              {(control) => (
                <input
                  id={control.id}
                  name="dayUsd"
                  type="number"
                  min="0"
                  step="any"
                  inputmode="decimal"
                  defaultValue={limit()?.dayUsd ?? ''}
                  disabled={save.working()}
                  aria-describedby={control.describedBy}
                  aria-invalid={control.invalid}
                />
              )}
            </Field>
            <Field label={text('monthLimit')} note={text('optional')} problem={problemOf(save.error(), 'monthUsd')}>
              {(control) => (
                <input
                  id={control.id}
                  name="monthUsd"
                  type="number"
                  min="0"
                  step="any"
                  inputmode="decimal"
                  defaultValue={limit()?.monthUsd ?? ''}
                  disabled={save.working()}
                  aria-describedby={control.describedBy}
                  aria-invalid={control.invalid}
                />
              )}
            </Field>
          </div>
          <ErrorMessage error={save.error()} />
          <div class={styles.buttons}>
            <button type="submit" class="primary" disabled={save.working()}>
              {text('saveBudget')}
            </button>
            <span role="status">{told()}</span>
          </div>
        </form>
      </Show>
      <Show when={keyLimits().length > 0}>
        <h3 class={styles.subheading}>{text('keyBudgets')}</h3>
        <ul class={styles.list}>
          <For each={keyLimits()}>
            {(one) => (
              <li class={styles.row}>
                <span>{text('keyHolder', { key: one.holder.replace(/^key:/, '') })}</span>
                <span class={styles.figure}>{text('perDay', { limit: limitOf(one.dayUsd) })}</span>
                <span class={styles.figure}>{text('perMonth', { limit: limitOf(one.monthUsd) })}</span>
              </li>
            )}
          </For>
        </ul>
      </Show>
    </section>
  );
}

/** People search: off until an owner turns it on with a purpose; every change is kept with who made it. */
function PeopleSearch(props: { search: ToolboxPeopleSearch; isOwner: boolean }) {
  const cache = useCache();
  const [isAsking, setIsAsking] = createSignal(false);
  const change = mutation({
    run: (body: { on: boolean; purpose?: string }) => setPeopleSearch({ body }),
    onDone: (search: ToolboxPeopleSearch) => {
      cache.write(['toolbox', 'people-search'], search);
      setIsAsking(false);
    },
  });
  function switched(on: boolean) {
    change.reset();
    if (on) setIsAsking(true);
    else change.start({ on: false });
  }
  function submit(event: SubmitEvent & { currentTarget: HTMLFormElement }) {
    event.preventDefault();
    const purpose = String(new FormData(event.currentTarget).get('purpose') ?? '').trim();
    change.start({ on: true, purpose });
  }
  return (
    <section class="panel" aria-labelledby="people-title">
      <div class={styles.itemHead}>
        <h2 class={styles.heading} id="people-title">
          {text('peopleSearch')}
        </h2>
        <Show when={props.isOwner} fallback={<span class={styles.meta}>{text(props.search.on ? 'peopleOn' : 'peopleOff')}</span>}>
          <Switch label={text('peopleSearch')} on={props.search.on || isAsking()} disabled={change.working()} onSwitch={switched} />
        </Show>
      </div>
      <p class={styles.muted}>{text('peopleNote')}</p>
      <Show when={props.search.on && props.search.purpose}>{(purpose) => <p>{text('purposeNow', { purpose: purpose() })}</p>}</Show>
      <Show when={!props.isOwner}>
        <p class={styles.muted}>{text('ownersPeople')}</p>
      </Show>
      <Show when={isAsking() && !props.search.on}>
        <form class={styles.form} onSubmit={submit}>
          <Field label={text('purpose')} help={text('purposeHelp', purposeLength)} problem={problemOf(change.error(), 'purpose')}>
            {(control) => (
              <textarea
                id={control.id}
                name="purpose"
                rows={3}
                maxlength={purposeLength.longest}
                required
                aria-describedby={control.describedBy}
                aria-invalid={control.invalid}
              />
            )}
          </Field>
          <div class={styles.buttons}>
            <button type="submit" class="primary" disabled={change.working()}>
              {text('turnOn')}
            </button>
            <button type="button" onClick={() => setIsAsking(false)}>
              {text('cancel')}
            </button>
          </div>
        </form>
      </Show>
      <ErrorMessage error={change.error()} />
      <Show when={props.search.changes.length > 0}>
        <h3 class={styles.subheading}>{text('changes')}</h3>
        <ul class={styles.list}>
          <For each={props.search.changes}>
            {(one) => (
              <li class={styles.row}>
                <span>{one.on ? text('turnedOn') : text('turnedOff')}</span>
                <span class={styles.muted}>{one.purpose ?? ''}</span>
                <span class={styles.meta}>{text('changedBy', { who: one.changedBy, time: timeOf(one.changedAt) })}</span>
              </li>
            )}
          </For>
        </ul>
      </Show>
    </section>
  );
}

/** What the workspace may spend on tools, and whether tools about persons may run. */
export default function Settings() {
  const isOwner = createMayChange('owner');
  const budget = query(() => ({ key: ['toolbox', 'budget'], read: (signal) => getToolBudget({ signal }) }));
  const people = query(() => ({ key: ['toolbox', 'people-search'], read: (signal) => getPeopleSearch({ signal }) }));
  return (
    <div class={styles.page}>
      <ErrorMessage error={budget.error() ?? people.error()} />
      <Show when={budget.data()}>{(found) => <Budget budget={found()} isOwner={isOwner()} />}</Show>
      <Show when={people.data()}>{(found) => <PeopleSearch search={found()} isOwner={isOwner()} />}</Show>
    </div>
  );
}
