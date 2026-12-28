// SPDX-License-Identifier: Apache-2.0
import { Dialog, ErrorMessage } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import {
  listVisibilitySlots,
  priceVisibilityRun,
  type PromptView,
  type RunEngineView,
  type RunNowView,
  runVisibilityNow,
  type SlotView,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { money, price as priceOf, WideTable } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const moment = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' });

const slotStates = ['planned', 'running', 'answered', 'refused', 'empty', 'failed', 'skipped', 'late'] as const;
const skipReasons = ['ceiling', 'paused', 'engine_off', 'no_key', 'route_paused', 'module_off'] as const;

function stateName(slot: SlotView) {
  const reason = skipReasons.find((one) => one === slot.reason);
  if (reason) return text(`skip.${reason}`);
  const state = slotStates.find((one) => one === slot.state);
  return state ? text(`slot.${state}`) : slot.state;
}

function EngineLine(props: { engine: RunEngineView }) {
  return (
    <li>
      <span>{props.engine.title}</span>
      <Show
        when={props.engine.priceMicros !== null && props.engine.priceMicros !== undefined}
        fallback={<span class={styles.variantMeta}>{props.engine.sentence ?? text('leftOut')}</span>}
      >
        <span class={`${styles.variantMeta} ${styles.number}`}>
          {priceOf(props.engine.priceMicros ?? 0)}
          <Show when={props.engine.defaultPlace}> · {text('fromDefaultPlace')}</Show>
        </span>
      </Show>
    </li>
  );
}

/** An amount of a sample, or nothing when there is none. */
function amountOf(micros: number | null | undefined) {
  return micros === null || micros === undefined ? '' : priceOf(micros);
}

/** The samples of one prompt, the latest due first: when, which engine, how it ended, what it was to cost and what the supplier said it cost. */
function Slots(props: { slots: readonly SlotView[]; titles: ReadonlyMap<string, string> }) {
  return (
    <Show when={props.slots.length > 0} fallback={<p class={styles.muted}>{text('noSlots')}</p>}>
      <WideTable label={text('slotList')}>
        <table class={styles.slots}>
          <caption class={styles.offscreen}>{text('slotList')}</caption>
          <thead>
            <tr>
              <th scope="col">{text('due')}</th>
              <th scope="col">{text('engine')}</th>
              <th scope="col">{text('state')}</th>
              <th scope="col" class={styles.amount}>{text('estimate')}</th>
              <th scope="col" class={styles.amount}>{text('reported')}</th>
            </tr>
          </thead>
          <tbody>
            <For each={props.slots}>
              {(slot) => (
                <tr>
                  <td class={styles.number}>{moment.format(new Date(slot.dueAt))}</td>
                  <td>{props.titles.get(slot.route) ?? slot.route}</td>
                  <td>{stateName(slot)}</td>
                  <td class={styles.amount}>{amountOf(slot.priceMicros)}</td>
                  <td class={styles.amount}>{amountOf(slot.reportedCostMicros)}</td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </WideTable>
    </Show>
  );
}

interface RunProps {
  projectId: string;
  prompt: PromptView;
  onClose: () => void;
}

/** Ask one prompt now: the price of every engine first, then the ask, then one slot per engine in the prompt's list. */
export function RunDialog(props: RunProps) {
  const cache = useCache();
  const path = () => ({ id: props.projectId, promptId: props.prompt.id });
  const priceKey = () => ['visibility', 'run', props.projectId, props.prompt.id];
  const slotsKey = () => ['visibility', 'slots', props.projectId, props.prompt.id];
  const price = query(() => ({ key: priceKey(), read: (signal) => priceVisibilityRun({ path: path(), signal }) }));
  const slots = query(() => ({ key: slotsKey(), read: (signal) => listVisibilitySlots({ path: path(), signal }) }));
  const [started, setStarted] = createSignal<RunNowView>();
  const run = mutation({
    run: (agreed: number) => runVisibilityNow({ path: path(), body: { priceMicros: agreed } }),
    onDone: (view) => setStarted(view),
    onFailed: (error) => {
      if (error instanceof ApiError && error.code === 'price_changed') cache.invalidate(priceKey());
    },
    onSettled: () => {
      cache.invalidate(slotsKey());
      cache.invalidate(priceKey());
      cache.invalidate(['visibility', 'status', props.projectId]);
    },
  });
  const titles = () => new Map((price.data()?.engines ?? []).map((engine) => [engine.route, engine.title]));
  const total = () => price.data()?.totalMicros ?? 0;
  const askable = () => (price.data()?.engines ?? []).filter((engine) => engine.priceMicros !== null && engine.priceMicros !== undefined).length;
  const left = () => price.data()?.leftMicros ?? undefined;
  const overCeiling = () => {
    const rest = left();
    return rest !== undefined && total() > rest;
  };
  return (
    <Dialog title={text('runTitle')} description={props.prompt.text} closeLabel={text('close')} open onOpenChange={(open) => !open && props.onClose()}>
      <div class={styles.form}>
        <Show when={started()} fallback={<p class={styles.hint}>{text('runNote')}</p>}>
          {(view) => (
            <p class="notice" role="status">
              {text('runStarted', { count: view().slots.length, number: numbers.format(view().slots.length), price: priceOf(view().totalMicros) })}
            </p>
          )}
        </Show>
        <Show when={!started() && !price.error()}>
          <section aria-label={text('runPrice')} class={styles.runPrice}>
            <Show when={price.data()} fallback={<p class={styles.muted}>{text('pricing')}</p>}>
              {(found) => (
                <>
                  <Show when={found().engines.length > 0} fallback={<p class={styles.muted}>{text('noEnginesOn')}</p>}>
                    <ul class={styles.variants}>
                      <For each={found().engines}>{(engine) => <EngineLine engine={engine} />}</For>
                    </ul>
                  </Show>
                  <Show when={found().judgeMicros > 0}>
                    <p class={styles.muted}>{text('judgeEach', { price: priceOf(found().judgeMicros) })}</p>
                  </Show>
                  <p class={styles.askedLine}>{text('runCosts', { count: askable(), number: numbers.format(askable()), price: priceOf(found().totalMicros) })}</p>
                  <Show when={left() !== undefined}>
                    <p class={overCeiling() ? 'notice' : styles.muted}>
                      {overCeiling() ? text('overCeiling', { price: money(left() ?? 0) }) : text('ceilingLeft', { price: money(left() ?? 0) })}
                    </p>
                  </Show>
                </>
              )}
            </Show>
          </section>
        </Show>
        <ErrorMessage error={price.error() ?? run.error()} />
        <div class={styles.buttons}>
          <Show when={!started() && !price.error()}>
            <button type="button" class="primary" disabled={!price.data() || askable() === 0 || overCeiling() || run.working()} onClick={() => run.start(total())}>
              {run.working() ? text('asking') : text('askNowFor', { price: priceOf(total()) })}
            </button>
          </Show>
          <button type="button" class="quiet" onClick={() => props.onClose()}>
            {started() ? text('done') : text('cancel')}
          </button>
        </div>
        <section aria-label={text('slotList')} class={styles.drafts}>
          <h3 class={styles.volumeTitle}>{text('slotList')}</h3>
          <ErrorMessage error={slots.error()} />
          <Show when={slots.data()} fallback={<p class={styles.muted}>{text('slotsLoading')}</p>}>
            {(found) => <Slots slots={found().slots} titles={titles()} />}
          </Show>
        </section>
      </div>
    </Dialog>
  );
}
