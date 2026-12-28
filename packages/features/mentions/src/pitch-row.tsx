// SPDX-License-Identifier: Apache-2.0
// One pitch of the list, and what stands under it once it is opened: its editor, or what went out and what followed.
import { createMayChange } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { getPitch, type OutreachThread, type Pitch } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { createSignal, Match, Show, Switch } from 'solid-js';
import { focusWhenShown } from './focus.ts';
import { HandoffLetter, readHandoff } from './handoff.tsx';
import { keys } from './keys.ts';
import styles from './mentions.module.css';
import { threadBadge } from './outreach.ts';
import { ByVersion } from './parts.tsx';
import { PitchDraft, PitchToRead } from './pitch-draft.tsx';
import type { Changed, Landing } from './pitch-parts.tsx';
import { isBeingWritten, pitchLine, pitchName, pitchStateLabel, wentOutLine } from './pitches.ts';
import own from './pitches.module.css';
import { text } from './texts/texts.ts';
import { Thread } from './thread.tsx';

/** How often a pitch is read while a model writes it, in milliseconds. */
const writingPause = 2000;

function SentPitch(props: { project: string; pitch: Pitch; onChanged: Changed }) {
  const handoff = readHandoff(
    () => props.project,
    () => props.pitch,
  );
  return (
    <div class={own.editor}>
      <div class={own.section}>
        <p class={own.standing}>{wentOutLine(props.pitch)}</p>
        <ErrorMessage error={handoff.error()} />
        <Show when={handoff.loading()}>
          <LoadingRows label={text('loadingSent')} rows={3} />
        </Show>
        <Show when={handoff.data()}>{(read) => <HandoffLetter handoff={read()} />}</Show>
      </div>
      <Show when={props.pitch.threadId}>
        {(thread) => <Thread project={props.project} thread={thread()} onChanged={props.onChanged} />}
      </Show>
    </div>
  );
}

/** A skipped pitch keeps the text that was set aside, so it can serve in another pitch. */
function SkippedPitch(props: { pitch: Pitch }) {
  const written = () => [props.pitch.subject, props.pitch.body].filter(Boolean).join('\n\n');
  return (
    <div class={own.editor}>
      <p class={own.standing}>{text('skippedPitch', { reason: props.pitch.skipReason ?? '' })}</p>
      <Show when={written()}>
        <div class={own.letter}>
          <p class={own.words}>{written()}</p>
        </div>
      </Show>
    </div>
  );
}

interface OpenPitchProps {
  project: string;
  base: string;
  id: string;
  landing: Landing | undefined;
  onChanged: Changed;
}

function OpenPitch(props: OpenPitchProps) {
  const mayChange = createMayChange();
  const [stale, setStale] = createSignal(false);
  const detail = query(() => ({
    key: keys.pitch(props.project, props.id),
    read: (signal) => getPitch({ path: { id: props.project, pitchId: props.id }, signal }),
    poll: (pitch) => (isBeingWritten(pitch?.writing) ? writingPause : false),
  }));
  const inState = (...states: readonly Pitch['state'][]) => {
    const pitch = detail.data();
    return pitch && states.includes(pitch.state) ? pitch : undefined;
  };
  function reloadChanged() {
    setStale(true);
    detail.readAgain();
  }
  return (
    <Switch fallback={<ErrorMessage error={detail.error()} />}>
      <Match when={detail.loading()}>
        <LoadingRows label={text('loadingPitch')} rows={4} />
      </Match>
      <Match when={inState('sent')}>
        {(pitch) => <SentPitch project={props.project} pitch={pitch()} onChanged={props.onChanged} />}
      </Match>
      <Match when={inState('skipped')}>{(pitch) => <SkippedPitch pitch={pitch()} />}</Match>
      <Match when={inState('draft', 'approved')}>
        {(open) => (
          <Show when={mayChange()} fallback={<PitchToRead project={props.project} pitch={open()} />}>
            <ByVersion item={open()}>
              {(pitch) => (
                <PitchDraft
                  project={props.project}
                  base={props.base}
                  pitch={pitch()}
                  stale={stale()}
                  landing={props.landing}
                  onSaved={() => setStale(false)}
                  onStale={reloadChanged}
                  onReload={() => detail.readAgain()}
                  onChanged={props.onChanged}
                />
              )}
            </ByVersion>
          </Show>
        )}
      </Match>
    </Switch>
  );
}

interface PitchRowProps {
  project: string;
  base: string;
  pitch: Pitch;
  /** The thread the pitch opened, once it was sent. */
  thread: OutreachThread | undefined;
  open: boolean;
  landing: Landing | undefined;
  onToggle: () => void;
  onChanged: Changed;
}

export function PitchRow(props: PitchRowProps) {
  const name = () => pitchName(props.pitch);
  const isOut = () => props.pitch.state === 'approved' || props.pitch.state === 'sent';
  return (
    <li class={styles.entry}>
      <div class={styles.about}>
        <div class={styles.head}>
          <a class="row-title" href={props.pitch.prospect.address} target="_blank" rel="noopener noreferrer" title={props.pitch.prospect.address}>
            {name()}
          </a>
          <span class={isOut() ? `${styles.tag} ${own.settled}` : styles.tag}>{pitchStateLabel(props.pitch.state)}</span>
          <Show when={props.thread}>{(thread) => <span class={styles.tag}>{threadBadge(thread())}</span>}</Show>
        </div>
        <p class={styles.facts}>{pitchLine(props.pitch)}</p>
      </div>
      <div class={styles.actions}>
        <button
          type="button"
          class="text-button"
          ref={focusWhenShown(() => props.landing === 'row')}
          aria-expanded={props.open ? 'true' : 'false'}
          aria-label={text(props.open ? 'closePitchFor' : 'openPitchFor', { name: name() })}
          onClick={() => props.onToggle()}
        >
          {text(props.open ? 'closePitch' : 'openPitch')}
        </button>
      </div>
      <Show when={props.open}>
        <div class={own.opened}>
          <OpenPitch project={props.project} base={props.base} id={props.pitch.id} landing={props.landing} onChanged={props.onChanged} />
        </div>
      </Show>
    </li>
  );
}
