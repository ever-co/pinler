// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ErrorMessage, Link, LoadingRows } from '@ever-pinler/kit-ui';
import type { FigureView, ReportView, TallyView } from '@ever-pinler/runtime-api-client/api';
import { For, Show } from 'solid-js';
import { createJudge, rulerLine } from './brand-state.ts';
import { Keeping } from './keeping.tsx';
import { Notices } from './notices.tsx';
import { WideTable } from './parts.tsx';
import { Stored } from './stored.tsx';
import { text } from './texts/texts.ts';
import { Tracking } from './tracking.tsx';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const percent = new Intl.NumberFormat('en', { style: 'percent', maximumFractionDigits: 1 });
const day = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeZone: 'UTC' });
const languageNames = new Intl.DisplayNames('en', { type: 'language' });
const figureNames = ['stateAccuracy', 'mentionsFound', 'falseMentions', 'recommendedF1', 'toneExact', 'oppositeTones', 'passageHolds', 'worstLanguage'] as const;
const states = ['named', 'other_meaning', 'other_company', 'knows_nothing', 'not_named'] as const;

function figureName(name: string) {
  const known = figureNames.find((one) => one === name);
  return known ? text(`figure.${known}`) : name;
}

function stateName(state: string) {
  const known = states.find((one) => one === state);
  return known ? text(`labelState.${known}`) : state;
}

function languageName(code: string) {
  return languageNames.of(code) ?? code;
}

function target(figure: FigureView) {
  const share = percent.format(figure.target);
  return figure.bound === 'atMost' ? text('atMost', { share }) : text('atLeast', { share });
}

/** The share as a thin bar, the target as a tick across it. */
function ShareBar(props: { figure: FigureView }) {
  const width = () => `${Math.round(props.figure.value * 1000) / 10}%`;
  const at = () => `${Math.round(props.figure.target * 1000) / 10}%`;
  return (
    <svg class={styles.shareBar} aria-hidden="true">
      <rect class={styles.shareTrack} width="100%" y="4" height="4" rx="2" />
      <rect class={styles.shareFill} width={width()} y="4" height="4" rx="2" />
      <rect class={styles.shareTarget} x={at()} width="2" height="12" transform="translate(-1 0)" />
    </svg>
  );
}

function FigureRow(props: { figure: FigureView }) {
  return (
    <tr>
      <th scope="row">{figureName(props.figure.name)}</th>
      <td data-label={text('share')}>
        <div class={styles.shareCell}>
          <span class={styles.amount}>{percent.format(props.figure.value)}</span>
          <ShareBar figure={props.figure} />
        </div>
      </td>
      <td data-label={text('target')}>{target(props.figure)}</td>
      <td class={styles.amount} data-label={text('counted')}>{text('countOf', { count: numbers.format(props.figure.count), total: numbers.format(props.figure.total) })}</td>
      <td class={styles.searches} data-label={text('status')}>
        <span class={styles.routeState} data-state={props.figure.met ? 'ok' : undefined} data-red={props.figure.met ? undefined : 'true'}>
          <span class={styles.routeDot} aria-hidden="true" />
          {props.figure.met ? text('meets') : text('misses')}
        </span>
      </td>
    </tr>
  );
}

/** The right states among the labels of each kind or language. */
function Tallies(props: { caption: string; heading: string; tallies: readonly TallyView[]; name: (key: string) => string }) {
  return (
    <WideTable label={props.caption}>
      <table class={styles.slots}>
        <caption class={styles.offscreen}>{props.caption}</caption>
        <thead>
          <tr>
            <th scope="col">{props.heading}</th>
            <th scope="col" class={styles.amount}>{text('rightShare')}</th>
            <th scope="col" class={styles.amount}>{text('rightOf')}</th>
          </tr>
        </thead>
        <tbody>
          <For each={props.tallies}>
            {(tally) => (
              <tr>
                <th scope="row">{props.name(tally.key)}</th>
                <td class={styles.amount}>{tally.total > 0 ? percent.format(tally.right / tally.total) : ''}</td>
                <td class={styles.amount}>{text('countOf', { count: numbers.format(tally.right), total: numbers.format(tally.total) })}</td>
              </tr>
            )}
          </For>
        </tbody>
      </table>
    </WideTable>
  );
}

function Report(props: { report: ReportView; version: string; byNames: boolean }) {
  const missed = () => props.report.figures.filter((figure) => !figure.met).length;
  return (
    <>
      <p class={styles.muted}>
        {text('measuredLine', {
          version: props.version,
          date: day.format(new Date(props.report.measuredAt)),
          answers: numbers.format(props.report.answers),
          labels: numbers.format(props.report.labels),
          set: props.report.setVersion,
        })}
      </p>
      <p>{missed() === 0 ? text('allMet') : text('someMissed', { count: missed(), number: numbers.format(missed()) })}</p>
      <Show when={props.byNames}>
        <p class={styles.hint}>{text('byNameOnlyNote')}</p>
      </Show>
      <div class={styles.tableBox}>
        <table class={`${styles.slots} ${styles.stacks}`}>
          <caption class={styles.offscreen}>{text('figureList')}</caption>
          <thead>
            <tr>
              <th scope="col">{text('figure')}</th>
              <th scope="col">{text('share')}</th>
              <th scope="col">{text('target')}</th>
              <th scope="col" class={styles.amount}>{text('counted')}</th>
              <th scope="col" class={styles.searches}>{text('status')}</th>
            </tr>
          </thead>
          <tbody>
            <For each={props.report.figures}>{(figure) => <FigureRow figure={figure} />}</For>
          </tbody>
        </table>
      </div>
      <div class={styles.tallies}>
        <Tallies caption={text('labelList')} heading={text('byLabel')} tallies={props.report.states} name={stateName} />
        <Tallies caption={text('languageList')} heading={text('byLanguage')} tallies={props.report.languages} name={languageName} />
      </div>
    </>
  );
}

/** The judge of the project: who rules on its answers, and how well that judge did on the held-out part of the
 * labelled set, each figure against the target it must meet before a model version ships. */
function Judge(props: { project: string }) {
  const judge = createJudge(() => props.project);
  return (
    <section class="panel" aria-labelledby="visibility-judge">
      <h2 id="visibility-judge" class={styles.heading}>
        {text('judge')}
      </h2>
      <p class={styles.hint}>{text('judgeNote')}</p>
      <ErrorMessage error={judge.error()} />
      <Show when={judge.data()} fallback={<LoadingRows label={text('judgeLoading')} rows={4} />}>
        {(found) => (
          <div class={styles.judge}>
            <p>{rulerLine(found())}</p>
            <Show when={found().report} fallback={<p class={styles.muted}>{text('notMeasured', { version: found().version })}</p>}>
              {(report) => <Report report={report()} version={found().version} byNames={found().judgedBy === 'names'} />}
            </Show>
          </div>
        )}
      </Show>
    </section>
  );
}

/** The settings of the section: whether the project is tracked, its judge with how accurate that judge is, how
 * long it keeps its answers, and what it stores. */
export default function Settings(props: SectionProps) {
  const id = () => props.project.id;
  return (
    <div class={styles.page}>
      <Notices project={id()} base={props.base} open="settings" />
      <p>
        <Link class="text-link" href={`${props.base}/visibility/brand`}>
          {text('toBrand')}
        </Link>
      </p>
      <Tracking project={id()} />
      <Judge project={id()} />
      <Keeping project={id()} />
      <Stored project={props.project} />
    </div>
  );
}
