// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, Link, LoadingRows } from '@ever-pinler/kit-ui';
import {
  type AnswerCohortGroup,
  type AnswerCohortMetric,
  type AnswerCohortReport,
  type AnswerCohortStats,
  type AnswerCohortWindow,
  compareAnswerCohorts,
} from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { createSignal, createUniqueId, For, Show } from 'solid-js';
import styles from './cohorts.module.css';
import { text } from './texts/texts.ts';
import type { Windows } from './windows.ts';

const evidenceSize = 5;
const pageSize = 10;
const signals = ['mention', 'citation'] as const;
type Signal = (typeof signals)[number];

const dayWords = { day: 'numeric', month: 'short', year: 'numeric', timeZone: 'UTC' } as const;
const timeWords = { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' } as const;
const changeWords = { maximumFractionDigits: 2, signDisplay: 'exceptZero' } as const;

const count = (value: number) => inBrowserLanguage.number(value);
const day = (date: string) => inBrowserLanguage.moment(new Date(date), dayWords);

/** Why something could not be read, with a way to ask again. */
export function Failure(props: { error: unknown; retry: string; onRetry: () => void }) {
  return (
    <Show when={props.error}>
      <div class={styles.failure}>
        <ErrorMessage error={props.error} />
        <button type="button" onClick={() => props.onRetry()}>
          {props.retry}
        </button>
      </div>
    </Show>
  );
}

/** What sets one group apart from another. A key stands in no sentence, so it is the settings as they came. */
export function groupKey(group: AnswerCohortGroup): string {
  const { providerId, series, prompt, engine, model, method, market, language } = group;
  return JSON.stringify([providerId, series, prompt, engine, model, method, market, language]);
}

/** How many answers said yes, of those that said anything. The words of a window without an answer say why. */
function Count(props: { metric: AnswerCohortMetric; stats: AnswerCohortStats }) {
  const missing = () => {
    if (props.stats.samples === 0) return text('noSamples');
    if (props.stats.returned === 0) return text('noAnswers');
    return '';
  };
  const known = () => props.metric.known > 0;
  const unknown = () => text('unknownCount', { count: props.metric.unknown });
  return (
    <Show when={!missing()} fallback={<span class={styles.muted}>{missing()}</span>}>
      <span class={known() ? undefined : styles.muted}>
        {known() ? text('positiveOfKnown', { positive: props.metric.positive, known: props.metric.known }) : text('unknown')}
      </span>
      <Show when={props.metric.unknown > 0}>
        <small>{known() ? unknown() : `${text('noneKnown')} · ${unknown()}`}</small>
      </Show>
    </Show>
  );
}

function WindowHead(props: { label: string; window: AnswerCohortWindow }) {
  return (
    <th scope="col">
      {props.label}
      <small>{text('range', { from: day(props.window.from), to: day(props.window.to) })}</small>
    </th>
  );
}

/** Every sample of both windows, whatever was asked. */
export function Samples(props: { report: AnswerCohortReport }) {
  const headingId = createUniqueId();
  const windows = () => [props.report.baseline, props.report.current];
  const counts = [
    { label: text('samples'), of: (window: AnswerCohortWindow) => window.samples },
    { label: text('answersReturned'), of: (window: AnswerCohortWindow) => window.returned },
    { label: text('noAnswerReturned'), of: (window: AnswerCohortWindow) => window.noAnswer },
  ];
  return (
    <section class={`panel ${styles.part}`} aria-labelledby={headingId}>
      <div>
        <h2 id={headingId} class={styles.title}>
          {text('samplesTitle')}
        </h2>
        <p class={styles.muted}>{text('samplesNote')}</p>
      </div>
      <table class={styles.counts} aria-labelledby={headingId}>
        <thead>
          <tr>
            <td />
            <WindowHead label={text('baseline')} window={props.report.baseline} />
            <WindowHead label={text('current')} window={props.report.current} />
          </tr>
        </thead>
        <tbody>
          <For each={counts}>
            {(row) => (
              <tr>
                <th scope="row">{row.label}</th>
                <For each={windows()}>{(window) => <td>{count(row.of(window))}</td>}</For>
              </tr>
            )}
          </For>
          <For each={signals}>
            {(signal) => (
              <tr>
                <th scope="row">{text(`total.${signal}`)}</th>
                <For each={windows()}>
                  {(window) => (
                    <td>
                      <Count metric={window[signal]} stats={window} />
                    </td>
                  )}
                </For>
              </tr>
            )}
          </For>
        </tbody>
      </table>
    </section>
  );
}

function Change(props: { group: AnswerCohortGroup; signal: Signal }) {
  const comparison = () => props.group.comparison;
  const change = () => (props.signal === 'mention' ? comparison().mentionDeltaPp : comparison().citationDeltaPp);
  const isWorthANote = () => comparison().status === 'comparable';
  const unknownIn = () => {
    const isUnknown = (window: AnswerCohortStats) => window[props.signal].known === 0;
    const { baseline, current } = props.group;
    if (isUnknown(baseline) && isUnknown(current)) return text('noSignalInEither');
    if (isUnknown(baseline)) return text('noSignalInBaseline');
    return isUnknown(current) ? text('noSignalInCurrent') : '';
  };
  return (
    <Show
      when={typeof change() === 'number'}
      fallback={
        <>
          <span class={styles.muted} role="img" aria-label={text('changeUnavailable')}>
            –
          </span>
          <Show when={isWorthANote() && unknownIn()}>
            <small>{unknownIn()}</small>
          </Show>
        </>
      }
    >
      {text('points', { change: inBrowserLanguage.number(change() ?? 0, changeWords) })}
    </Show>
  );
}

function Signals(props: { group: AnswerCohortGroup }) {
  return (
    <table class={styles.counts} aria-label={text('signalTable')}>
      <thead>
        <tr>
          <th scope="col">{text('signal')}</th>
          <th scope="col">{text('baseline')}</th>
          <th scope="col">{text('current')}</th>
          <th scope="col">{text('changeColumn')}</th>
        </tr>
      </thead>
      <tbody>
        <For each={signals}>
          {(signal) => (
            <tr>
              <th scope="row">{text(`signal.${signal}`)}</th>
              <td>
                <Count metric={props.group.baseline[signal]} stats={props.group.baseline} />
              </td>
              <td>
                <Count metric={props.group.current[signal]} stats={props.group.current} />
              </td>
              <td>
                <Change group={props.group} signal={signal} />
              </td>
            </tr>
          )}
        </For>
      </tbody>
    </table>
  );
}

function RunLinks(props: { label: string; stats: AnswerCohortStats; base: string }) {
  return (
    <div>
      <h4>{props.label}</h4>
      <p class={styles.muted}>{text('returnedAndNot', { returned: props.stats.returned, not: props.stats.noAnswer })}</p>
      <Show when={props.stats.evidence.length === 0 && props.stats.samples > 0}>
        <p class={styles.muted}>{text('noMoreSamples')}</p>
      </Show>
      <ul>
        <For each={props.stats.evidence} keyed={(sample) => `${sample.runId} ${sample.observedAt} ${sample.state}`}>
          {(sample) => (
            <li>
              <Link class="text-link" href={`${props.base}/runs/${encodeURIComponent(sample().runId)}`}>
                {text('sampleOf', { time: inBrowserLanguage.moment(new Date(sample().observedAt), timeWords), run: sample().runId.slice(0, 8) })}
              </Link>
              <small>
                {text(`dateSource.${sample().dateSource}`)} · {text(`answer.${sample().state}`)}
              </small>
            </li>
          )}
        </For>
      </ul>
    </div>
  );
}

interface GroupProps {
  group: AnswerCohortGroup;
  project: string;
  base: string;
  windows: Windows;
  /** Where the page of groups starts, which finds the group again when more of its evidence is read. */
  offset: number;
}

/** The runs behind the counts, five of each window at a time. The first five came with the group. */
function Evidence(props: GroupProps) {
  const [skipped, setSkipped] = createSignal(0);
  const older = query(() => ({
    key: ['research', 'cohorts', props.project, props.windows, props.offset, 'evidence', skipped()],
    read: (signal) =>
      compareAnswerCohorts({
        path: { id: props.project },
        query: { ...props.windows, limit: pageSize, offset: props.offset, evidenceLimit: evidenceSize, evidenceOffset: skipped() },
        signal,
      }),
    when: skipped() > 0,
  }));
  const shown = () => {
    if (skipped() === 0) return props.group;
    return older.data()?.groups.find((group) => groupKey(group) === groupKey(props.group));
  };
  const total = () => Math.max(props.group.baseline.samples, props.group.current.samples);
  return (
    <details class={styles.evidence}>
      <summary>{text('runEvidence')}</summary>
      <p class={styles.muted}>
        {text('series')} <code>{props.group.series}</code>
      </p>
      <Show when={skipped() > 0}>
        <Show when={older.loading()}>
          <LoadingRows label={text('loadingOlder')} rows={3} />
        </Show>
        <Failure error={older.error()} retry={text('retryEvidence')} onRetry={older.readAgain} />
        <Show when={older.succeeded() && !shown()}>
          <p>{text('groupGone')}</p>
        </Show>
      </Show>
      <Show when={shown()}>
        {(group) => (
          <div class={styles.runs}>
            <RunLinks label={text('baseline')} stats={group().baseline} base={props.base} />
            <RunLinks label={text('current')} stats={group().current} base={props.base} />
          </div>
        )}
      </Show>
      <Show when={total() > evidenceSize}>
        <nav class={styles.pager} aria-label={text('evidencePages')}>
          <button type="button" disabled={skipped() === 0} onClick={() => setSkipped(skipped() - evidenceSize)}>
            {text('newerEvidence')}
          </button>
          <span>{text('pageOf', { page: skipped() / evidenceSize + 1, pages: Math.ceil(total() / evidenceSize) })}</span>
          <button type="button" disabled={skipped() + evidenceSize >= total()} onClick={() => setSkipped(skipped() + evidenceSize)}>
            {text('olderEvidence')}
          </button>
        </nav>
      </Show>
    </details>
  );
}

/** One question asked with the same settings in both windows, or in one of them. */
export function PromptGroup(props: GroupProps) {
  const settings = () =>
    [
      [text('engine'), props.group.engine],
      [text('model'), props.group.model],
      [text('method'), props.group.method],
      [text('market'), props.group.market],
      [text('language'), props.group.language],
      [text('supplier'), props.group.providerId],
    ] as const;
  return (
    <article class={styles.group}>
      <div class={styles.prompt}>
        <h3>{props.group.prompt || text('noPrompt')}</h3>
        <span class={styles.standing} data-standing={props.group.comparison.status}>
          {text(`standing.${props.group.comparison.status}`)}
        </span>
      </div>
      <dl class={styles.settings}>
        <For each={settings()} keyed={([name]) => name}>
          {(setting) => (
            <div>
              <dt>{setting()[0]}</dt>
              <dd>{setting()[1] || text('unknown')}</dd>
            </div>
          )}
        </For>
      </dl>
      <Signals group={props.group} />
      <Evidence {...props} />
    </article>
  );
}
