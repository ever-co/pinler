// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { getVisibilityStatus, type QueueView, type RouteStatusView, type RouteTestView } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const moment = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' });
const routeStates = ['ok', 'failing', 'paused', 'late', 'idle'] as const;
const testOutcomes = ['answered', 'refused', 'empty', 'queued', 'failed'] as const;
const searchStates = ['shown', 'hidden', 'not_offered'] as const;
/** The states that read red: the route failed and is not known to work again. */
const red = new Set(['failing', 'paused']);

function stateName(state: string) {
  const known = routeStates.find((one) => one === state);
  return known ? text(`route.${known}`) : state;
}

/** Why a route reads as it does, in one quiet line under its state. */
function stateDetail(route: RouteStatusView) {
  if (route.pausedUntil) return text('restsUntil', { time: moment.format(new Date(route.pausedUntil)) });
  if (route.failuresInARow === 0 || !route.failedAt) return undefined;
  const time = moment.format(new Date(route.failedAt));
  return text('failuresInARow', { count: route.failuresInARow, number: numbers.format(route.failuresInARow), time });
}

function testName(outcome: string) {
  const known = testOutcomes.find((one) => one === outcome);
  return known ? text(`test.${known}`) : outcome;
}

/** How long the daily test took or why it failed, and when it was asked. */
function testDetail(test: RouteTestView) {
  const time = moment.format(new Date(test.askedAt));
  if (test.seconds !== null && test.seconds !== undefined) return text('testTook', { number: numbers.format(test.seconds), time });
  if (test.code) return text('testCode', { code: test.code, time });
  return text('testAt', { time });
}

/** Whether the engine shows its searches, as its latest answer of the day says, and how many answers showed them. */
function Searches(props: { route: RouteStatusView }) {
  const state = () => searchStates.find((one) => one === props.route.searches);
  return (
    <Show when={state()}>
      {(known) => (
        <>
          {text(`routeSearches.${known()}`)}
          <Show when={known() === 'shown'}>
            <span class={styles.routeDetail}>{text('searchesIn', { count: props.route.searchesShown, number: numbers.format(props.route.searchesShown) })}</span>
          </Show>
        </>
      )}
    </Show>
  );
}

function DailyTest(props: { test: RouteTestView | null | undefined }) {
  return (
    <Show when={props.test}>
      {(test) => (
        <>
          <span class={styles.testOutcome} data-red={test().outcome === 'failed' ? 'true' : undefined}>
            {testName(test().outcome)}
          </span>
          <span class={styles.routeDetail}>{testDetail(test())}</span>
        </>
      )}
    </Show>
  );
}

function Queue(props: { queue: QueueView; late: number }) {
  const parts = () => [
    { label: text('queueDue'), value: props.queue.due },
    { label: text('queueBackingOff'), value: props.queue.backingOff },
    { label: text('queueRunning'), value: props.queue.running },
    { label: text('queueCollecting'), value: props.queue.collecting },
    { label: text('lateInDay'), value: props.late },
  ];
  return (
    <dl class={styles.queue}>
      <For each={parts()}>
        {(part) => (
          <div>
            <dt>{part.label}</dt>
            <dd>{numbers.format(part.value)}</dd>
          </div>
        )}
      </For>
    </dl>
  );
}

function RouteRow(props: { route: RouteStatusView; title: string; tested: boolean }) {
  const detail = () => stateDetail(props.route);
  return (
    <tr>
      <td>{props.title}</td>
      <td data-label={text('status')}>
        <span>
          <span class={styles.routeState} data-state={props.route.state} data-red={red.has(props.route.state) ? 'true' : undefined}>
            <span class={styles.routeDot} aria-hidden="true" />
            {stateName(props.route.state)}
          </span>
          <Show when={detail()}>{(line) => <span class={styles.routeDetail}>{line()}</span>}</Show>
        </span>
      </td>
      <Show when={props.tested}>
        <td data-label={text('dailyTest')}>
          <span>
            <DailyTest test={props.route.test} />
          </span>
        </td>
      </Show>
      <td class={styles.amount} data-label={text('answeredCount')}>
        {numbers.format(props.route.answered)}
      </td>
      <td class={styles.amount} data-label={text('failedCount')}>
        {numbers.format(props.route.failed)}
      </td>
      <td class={styles.amount} data-label={text('lateCount')}>
        {numbers.format(props.route.late)}
      </td>
      <td class={styles.amount} data-label={text('medianTime')}>
        {props.route.medianSeconds === null || props.route.medianSeconds === undefined ? '' : text('seconds', { number: numbers.format(props.route.medianSeconds) })}
      </td>
      <td class={styles.searches} data-label={text('searches')}>
        <span>
          <Searches route={props.route} />
        </span>
      </td>
    </tr>
  );
}

/** How the schedule of a project is doing: what its slots wait for, and the last day of each saved engine from its
 * real samples. A route that fails reads red at once. */
export function RouteStatus(props: { project: string; titles: ReadonlyMap<string, string> }) {
  const status = query(() => ({
    key: ['visibility', 'status', props.project],
    read: (signal) => getVisibilityStatus({ path: { id: props.project }, signal }),
  }));
  const routes = () => status.data()?.routes ?? [];
  /** The operator set a daily test, and it asked a route of this project in the last day. */
  const tested = () => routes().some((route) => route.test);
  return (
    <section class="panel" aria-labelledby="visibility-route-status">
      <h2 id="visibility-route-status" class={styles.heading}>
        {text('routeStatus')}
      </h2>
      <p class={styles.hint}>{text('routeStatusNote')}</p>
      <ErrorMessage error={status.error()} />
      <Show when={status.data()} fallback={<LoadingRows label={text('routeStatusLoading')} rows={2} />}>
        {(found) => (
          <>
            <Queue queue={found().queue} late={found().late.length} />
            <Show when={routes().length > 0} fallback={<p class={styles.muted}>{text('noSavedEngines')}</p>}>
              <div class={styles.tableBox}>
                <table class={`${styles.slots} ${styles.stacks}`}>
                  <caption class={styles.offscreen}>{text('routeStatusList')}</caption>
                  <thead>
                    <tr>
                      <th scope="col">{text('engine')}</th>
                      <th scope="col">{text('status')}</th>
                      <Show when={tested()}>
                        <th scope="col">{text('dailyTest')}</th>
                      </Show>
                      <th scope="col" class={styles.amount}>{text('answeredCount')}</th>
                      <th scope="col" class={styles.amount}>{text('failedCount')}</th>
                      <th scope="col" class={styles.amount}>{text('lateCount')}</th>
                      <th scope="col" class={styles.amount}>{text('medianTime')}</th>
                      <th scope="col" class={styles.searches}>{text('searches')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    <For each={routes()}>{(route) => <RouteRow route={route} title={props.titles.get(`${route.plugin} ${route.route}`) ?? route.route} tested={tested()} />}</For>
                  </tbody>
                </table>
              </div>
              <Show when={tested()}>
                <p class={styles.hint}>{text('dailyTestNote')}</p>
              </Show>
            </Show>
          </>
        )}
      </Show>
    </section>
  );
}
