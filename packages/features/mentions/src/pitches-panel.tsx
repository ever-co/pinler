// SPDX-License-Identifier: Apache-2.0
// The pitches of a project: a short e-mail per shortlisted page, checked, approved, and sent by the person themselves.
import { createMayChange, ForEditors } from '@ever-pinler/contract-feature/view';
import { downloadFile, Empty, ErrorMessage, Field, Link, LoadingRows, NativeSelect, toCsv } from '@ever-pinler/kit-ui';
import {
  listOutreachThreads,
  listPitches,
  type OutreachThread,
  type Pitch,
  type PitchList,
  type PitchState,
  prepareFollowUp,
} from '@ever-pinler/runtime-api-client/api';
import { type Change, mutation, query } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { ApproveSeveral } from './approve-several.tsx';
import { FollowUps } from './follow-ups.tsx';
import { keys } from './keys.ts';
import { pageRange, pageSize } from './lines.ts';
import styles from './mentions.module.css';
import { NewPitch } from './new-pitch.tsx';
import { everyReportLine, isFollowUpDue, outreachReportRows, preparedFollowUpsLine } from './outreach.ts';
import { Notice, Pager } from './parts.tsx';
import { type Changed, type Landing, usePitches } from './pitch-parts.tsx';
import { PitchRow } from './pitch-row.tsx';
import { pitchMovedLine, pitchStateLabel, pitchStateOf, pitchStates, readyForBatch } from './pitches.ts';
import own from './pitches.module.css';
import { Sender } from './sender.tsx';
import { text } from './texts/texts.ts';

/**
 * One page of the largest size covers the sent pitches of almost every project. A row whose thread falls beyond it
 * shows no badge.
 */
const mostThreads = 200;

function ReportActions(props: { project: string }) {
  const download = mutation({
    run: () => everyReportLine(props.project),
    onDone: (lines) =>
      downloadFile(`outreach-report-${props.project}.csv`, toCsv(outreachReportRows(lines)), 'text/csv;charset=utf-8'),
  });
  return (
    <>
      <Link class="text-link" href={`/print/outreach/${encodeURIComponent(props.project)}`}>
        {text('printReport')}
      </Link>
      <button type="button" class="text-button" disabled={download.working()} onClick={() => download.start()}>
        {text('downloadReport')}
      </button>
      <ErrorMessage error={download.error()} />
    </>
  );
}

interface DueNoticeProps {
  due: number;
  /** How many of them this page can prepare in one go. */
  ready: number;
  showsSent: boolean;
  prepare: Change<void, number>;
  onShowSent: () => void;
}

function DueNotice(props: DueNoticeProps) {
  return (
    <Show when={props.due > 0}>
      <div class={`notice ${own.due}`}>
        <span>{text('followUpsDue', { count: props.due })}</span>
        <Show when={!props.showsSent}>
          <button type="button" class="text-button" onClick={() => props.onShowSent()}>
            {text('showSent')}
          </button>
        </Show>
        <Show when={props.ready > 0}>
          <button type="button" class="text-button" disabled={props.prepare.working()} onClick={() => props.prepare.start()}>
            {props.prepare.working() ? text('preparing') : text('prepareFollowUps')}
          </button>
        </Show>
      </div>
    </Show>
  );
}

const hasAny = ({ counts }: PitchList) => pitchStates.some((state) => counts[state] > 0);
const isOpenState = (state: PitchState) => state === 'draft' || state === 'approved';

/** The pitch in view, and where in it a person goes on after a change that drew it again. */
interface Opened {
  id: string;
  landing?: Landing;
}

export function Pitches(props: { project: string; base: string }) {
  const mayChange = createMayChange();
  const pitches = usePitches(() => props.project);
  const [state, setState] = createSignal<PitchState>('draft');
  const [offset, setOffset] = createSignal(0);
  const [opened, setOpened] = createSignal<Opened>();
  const [moved, setMoved] = createSignal<string>();
  const threads = query(() => ({
    key: keys.threads(props.project),
    read: (signal) => listOutreachThreads({ path: { id: props.project }, query: { limit: mostThreads, offset: 0 }, signal }),
  }));
  const list = query(() => ({
    key: keys.pitches(props.project, state(), offset()),
    read: (signal) =>
      listPitches({ path: { id: props.project }, query: { state: state(), limit: pageSize, offset: offset() }, signal }),
    // The page before stays in view while the next one loads.
    keepPrevious: true,
  }));
  function show(next: PitchState, line?: string) {
    setState(next);
    setOffset(0);
    setOpened(undefined);
    setMoved(line);
  }
  const listedThreads = () => threads.data()?.threads ?? [];
  const due = () => listedThreads().filter(isFollowUpDue);
  const followUps = mutation({
    // The server answers with the draft already open in a thread, so preparing again after a failure is safe.
    run: async () => {
      const waiting = due();
      for (const thread of waiting) await prepareFollowUp({ path: { id: props.project, threadId: thread.id } });
      return waiting.length;
    },
    onDone: (count) => show('draft', preparedFollowUpsLine(count)),
    onSettled: () => pitches.refresh(),
  });
  /** A pitch still open stays in view under its new state. One that was sent or skipped leaves the list with a line. */
  const follow: Changed = (pitch, landing) => {
    if (!isOpenState(pitch.state)) {
      setOpened(undefined);
      setMoved(pitchMovedLine(pitch));
      return pitches.refresh();
    }
    if (pitch.state !== state()) show(pitch.state);
    setMoved(undefined);
    setOpened(landing ? { id: pitch.id, landing } : { id: pitch.id });
    return pitches.refresh();
  };
  function toggle(id: string) {
    setMoved(undefined);
    setOpened((current) => (current?.id === id ? undefined : { id }));
  }
  const known = () => {
    const data = list.data();
    return data && hasAny(data) ? data : undefined;
  };
  const listed = () => list.data()?.pitches ?? [];
  const ready = () => (mayChange() && state() === 'draft' ? listed().filter(readyForBatch) : []);
  // A draft of a follow-up belongs to a thread that is still open, so only what went out shows where its thread stands.
  const threadOf = (pitch: Pitch): OutreachThread | undefined =>
    pitch.state === 'sent' ? listedThreads().find(({ id }) => id === pitch.threadId) : undefined;
  const states = (counts: PitchList['counts']) =>
    pitchStates.map((one) => ({ value: one, label: text('stateCount', { state: pitchStateLabel(one), count: counts[one] }) }));
  return (
    <section class="panel" aria-labelledby="pitches-title">
      <div class="panel-title">
        <h2 id="pitches-title">{text('pitchesTitle')}</h2>
        <div class={styles.actions}>
          <Show when={listed().length > 0 && list.data()}>
            {(data) => <span class="counter">{pageRange(data(), listed().length)}</span>}
          </Show>
          <Show when={listedThreads().length > 0}>
            <ReportActions project={props.project} />
          </Show>
        </div>
      </div>
      <p class={styles.intro}>{text('pitchesIntro')}</p>
      <ForEditors>
        <details class={styles.more}>
          <summary>{text('sender')}</summary>
          <Sender project={props.project} />
        </details>
        <details class={styles.more}>
          <summary>{text('followUps')}</summary>
          <FollowUps project={props.project} />
        </details>
        <NewPitch project={props.project} onPrepared={follow} />
      </ForEditors>
      <Show when={known()}>
        {(data) => (
          <div class={`${styles.filters} ${own.list}`}>
            <Field label={text('show')}>
              {(control) => (
                <NativeSelect id={control.id} value={state()} choices={states(data().counts)} onPick={(value) => show(pitchStateOf(value))} />
              )}
            </Field>
          </div>
        )}
      </Show>
      <Show when={ready().length > 1}>
        <details class={styles.more}>
          <summary>{text('approveSeveral', { count: ready().length })}</summary>
          <ApproveSeveral
            project={props.project}
            pitches={ready()}
            onDone={(line) => {
              setOpened(undefined);
              setMoved(line);
            }}
          />
        </details>
      </Show>
      <Notice words={moved()} />
      <DueNotice
        due={threads.data()?.followUpsDue ?? 0}
        ready={mayChange() ? due().length : 0}
        showsSent={state() === 'sent'}
        prepare={followUps}
        onShowSent={() => show('sent')}
      />
      <ErrorMessage error={list.error() ?? followUps.error()} />
      <Show when={list.loading()}>
        <LoadingRows label={text('loadingPitches')} rows={3} />
      </Show>
      <Show when={list.data() && !known()}>
        <Empty title={text('noPitches')} icon="send">
          <ForEditors first>
            <p>{text('noPitchesNote')}</p>
          </ForEditors>
        </Empty>
      </Show>
      <Show when={known() && listed().length === 0}>
        <p class="muted">{text('noneInState', { state: pitchStateLabel(state()).toLowerCase() })}</p>
      </Show>
      <Show when={listed().length > 0}>
        <ul class={styles.entries}>
          <For each={listed()} keyed={(pitch) => pitch.id}>
            {(pitch) => (
              <PitchRow
                project={props.project}
                base={props.base}
                pitch={pitch()}
                thread={threadOf(pitch())}
                open={opened()?.id === pitch().id}
                landing={opened()?.id === pitch().id ? opened()?.landing : undefined}
                onToggle={() => toggle(pitch().id)}
                onChanged={follow}
              />
            )}
          </For>
        </ul>
      </Show>
      <Pager
        label={text('pagerOfPitches')}
        list={list.data()}
        shown={listed().length}
        offset={offset()}
        waiting={list.previous()}
        onOffset={setOffset}
      />
    </section>
  );
}
