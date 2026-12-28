// SPDX-License-Identifier: Apache-2.0
import type { ReportSettings, SectionProps } from '@ever-pinler/contract-feature';
import { ForEditors, Slot, useFrame } from '@ever-pinler/contract-feature/view';
import { Empty, Link, LoadingRows } from '@ever-pinler/kit-ui';
import { type AnswerCohortReport, compareAnswerCohorts } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { useSearchParams } from '@solidjs/router';
import { createEffect, createSignal, createUniqueId, For, Show, untrack } from 'solid-js';
import styles from './cohorts.module.css';
import { Failure, groupKey, PromptGroup, Samples } from './cohort-groups.tsx';
import { text } from './texts/texts.ts';
import { offsetOf, problemOf, recentWindows, type Windows, windowKeys } from './windows.ts';

const pageSize = 10;
const guide = 'https://docs.pinler.com/answer-cohorts/';

type Address = Partial<Windows> & { offset?: string; view?: string };

/** The windows as they are typed, kept apart from the address until they are applied. A refusal wipes nothing. */
function WindowForm(props: { windows: Windows; onApply: (windows: Windows) => void }) {
  const [draft, setDraft] = createSignal(untrack(() => props.windows));
  const [problem, setProblem] = createSignal('');
  const headingId = createUniqueId();
  const problemId = createUniqueId();
  // Windows that change in the address, as on the way back, stand in the fields as well.
  createEffect(
    () => JSON.stringify(props.windows),
    () => {
      setDraft(untrack(() => props.windows));
    },
  );
  function apply(event: SubmitEvent) {
    event.preventDefault();
    const found = problemOf(draft());
    setProblem(found ? text(found) : '');
    if (!found) props.onApply(draft());
  }
  function change(key: keyof Windows, value: string) {
    setDraft({ ...draft(), [key]: value });
    setProblem('');
  }
  const day = (key: keyof Windows) => (
    <label>
      {key.endsWith('From') ? text('from') : text('to')}
      <input
        type="date"
        name={key}
        required
        value={draft()[key]}
        aria-label={text(`day.${key}`)}
        aria-describedby={problem() ? problemId : undefined}
        onInput={(event) => change(key, event.currentTarget.value)}
      />
    </label>
  );
  return (
    <form class={styles.windows} aria-labelledby={headingId} onSubmit={apply}>
      <div>
        <h2 id={headingId} class={styles.title}>
          {text('windows')}
        </h2>
        <p class={styles.muted}>{text('windowsNote')}</p>
      </div>
      <div class={styles.dates}>
        <fieldset>
          <legend>{text('baselineWindow')}</legend>
          <div>
            {day('baselineFrom')}
            {day('baselineTo')}
          </div>
        </fieldset>
        <fieldset>
          <legend>{text('currentWindow')}</legend>
          <div>
            {day('currentFrom')}
            {day('currentTo')}
          </div>
        </fieldset>
        <button type="submit" class="primary">
          {text('compareWindows')}
        </button>
      </div>
      <Show when={problem()}>
        <p id={problemId} class="notice error" role="alert">
          {problem()}
        </p>
      </Show>
    </form>
  );
}

interface GroupsProps {
  report: AnswerCohortReport;
  project: string;
  base: string;
  windows: Windows;
  onOffset: (offset: number) => void;
}

function Groups(props: GroupsProps) {
  const headingId = createUniqueId();
  const total = () => props.report.totalGroups;
  const offset = () => props.report.offset;
  const shown = () => props.report.groups.length;
  return (
    <section class={`panel ${styles.part}`} aria-labelledby={headingId}>
      <div>
        <h2 id={headingId} class={styles.title}>
          {text('promptComparison')}
        </h2>
        <p class={styles.muted}>
          <strong>{text('comparableGroups', { comparable: props.report.comparableGroups, total: total() })}</strong> {text('comparableNote')}
        </p>
        <p class={styles.muted}>
          {text('countsNote')}{' '}
          <a class="text-link" href={guide}>
            {text('readingGuide')}
          </a>
        </p>
      </div>
      <Show when={props.report.comparableGroups === 0}>
        <p class={styles.note}>{text('noneComparable')}</p>
      </Show>
      <div class={styles.groups}>
        <For each={props.report.groups} keyed={groupKey}>
          {(group) => <PromptGroup group={group()} project={props.project} base={props.base} windows={props.windows} offset={offset()} />}
        </For>
      </div>
      <Show when={shown() === 0}>
        <p>
          {text('noGroupsHere')}{' '}
          <button type="button" class="text-button" onClick={() => props.onOffset(0)}>
            {text('firstPage')}
          </button>
        </p>
      </Show>
      <Show when={total() > pageSize}>
        <nav class={styles.pager} aria-label={text('groupPages')}>
          <button type="button" disabled={offset() === 0} onClick={() => props.onOffset(Math.max(0, offset() - pageSize))}>
            {text('previousGroups')}
          </button>
          <Show when={shown() > 0}>
            <span>{text('groupRange', { first: offset() + 1, last: offset() + shown(), total: total() })}</span>
          </Show>
          <button type="button" disabled={offset() + pageSize >= total()} onClick={() => props.onOffset(offset() + pageSize)}>
            {text('nextGroups')}
          </button>
        </nav>
      </Show>
    </section>
  );
}

/** What answers said in one window of days against another, for each question asked with the same settings. */
export default function AnswerCohorts(props: SectionProps) {
  const [search, setSearch] = useSearchParams<Address>();
  const usual = recentWindows();
  const windows = (): Windows => {
    const chosen = { ...usual };
    for (const key of windowKeys) chosen[key] = search[key] ?? usual[key];
    return chosen;
  };
  const offset = () => offsetOf(search.offset);
  const problem = () => problemOf(windows());
  const frame = useFrame();
  const [opened, setOpened] = createSignal<string>();
  const hasDays = () => windowKeys.some((key) => search[key]);
  /** The address names a saved view and no days: the report waits for the days of the view. */
  const isOpening = () => Boolean(search.view) && opened() !== search.view && !hasDays() && frame.features().reportTools.length > 0;
  function open(settings: ReportSettings) {
    if (!hasDays()) setSearch({ ...settings }, { replace: true });
    setOpened(search.view);
  }
  const settings = (): ReportSettings => (offset() > 0 ? { ...windows(), offset: offset() } : { ...windows() });
  const report = query(() => ({
    key: ['research', 'cohorts', props.project.id, windows(), offset()],
    read: (signal) =>
      compareAnswerCohorts({ path: { id: props.project.id }, query: { ...windows(), limit: pageSize, offset: offset() }, signal }),
    when: !problem() && !isOpening(),
    keepPrevious: true,
  }));
  const show = (next: Partial<Record<keyof Address, string | number>>) => setSearch({ ...next });
  return (
    <div class={styles.page}>
      <Show when={!isOpening()}>
        <div class="panel">
          <WindowForm windows={windows()} onApply={(next) => show({ ...next, offset: undefined })} />
        </div>
      </Show>
      <Show when={!problem()}>
        <Slot
          name="reportTools"
          given={{ project: props.project, base: props.base, report: 'answer-cohorts', settings: settings(), view: search.view, onOpen: open }}
        />
      </Show>
      <Show when={problem()}>
        {(key) => (
          <p class="notice error" role="alert">
            {text(key())}
          </p>
        )}
      </Show>
      <Failure error={report.error()} retry={text('retryComparison')} onRetry={report.readAgain} />
      <Show when={report.loading()}>
        <LoadingRows label={text('loadingCohorts')} rows={6} />
      </Show>
      <Show when={!problem() && report.data()}>
        {(found) => (
          <Show
            when={found().totalGroups > 0}
            fallback={
              <div class="panel">
                <Empty title={text('noSamplesTitle')} icon="columns">
                  <p>{text('noSamplesHint')}</p>
                  <ForEditors first>
                    <Link class="button-link" href={`${props.base}/research`}>
                      {text('newResearch')}
                    </Link>
                  </ForEditors>
                </Empty>
              </div>
            }
          >
            <Samples report={found()} />
            <Groups
              report={found()}
              project={props.project.id}
              base={props.base}
              windows={windows()}
              onOffset={(next) => show({ offset: next || undefined })}
            />
          </Show>
        )}
      </Show>
    </div>
  );
}
