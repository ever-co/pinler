// SPDX-License-Identifier: Apache-2.0
// Approving several pitches in one go. Every text stands in full beside its box, and each is approved by the content it
// had when its box was ticked, so a text that changes afterwards is refused by the server and never approved unread.
import { ErrorMessage } from '@ever-pinler/kit-ui';
import { approvePitches, type Pitch } from '@ever-pinler/runtime-api-client/api';
import { mutation } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { dayOf } from './lines.ts';
import styles from './mentions.module.css';
import { Checks, Footer, usePitches } from './pitch-parts.tsx';
import { batchApprovalLine, pitchName } from './pitches.ts';
import own from './pitches.module.css';
import { text } from './texts/texts.ts';

/** The content of each ticked pitch as it was read, by the id of the pitch. */
type Ticked = Readonly<Record<string, string>>;

function without(ticked: Ticked, id: string): Ticked {
  return Object.fromEntries(Object.entries(ticked).filter(([one]) => one !== id));
}

function BatchPitch(props: { pitch: Pitch; ticked: string | undefined; disabled: boolean; onTick: (ticked: boolean) => void }) {
  const changedSince = () => props.ticked !== undefined && props.ticked !== props.pitch.contentHash;
  const line = () => text('toAndSubject', { address: props.pitch.recipient ?? text('noAddressInSentence'), subject: props.pitch.subject });
  return (
    <li class={own.section}>
      <label class="check">
        <input
          type="checkbox"
          checked={props.ticked !== undefined}
          disabled={props.disabled}
          onChange={(event) => props.onTick(event.currentTarget.checked)}
        />
        {text('approveFor', { name: pitchName(props.pitch) })}
      </label>
      <Show when={changedSince()}>
        <p class="notice" role="status">
          {text('changedAfterTick')}
        </p>
      </Show>
      <p class={styles.facts}>{line()}</p>
      <Show when={props.pitch.siteWrittenAt}>{(at) => <p class={styles.facts}>{text('wroteToSite', { day: dayOf(at()) })}</p>}</Show>
      <div class={own.letter}>
        <p class={own.words}>{props.pitch.body}</p>
      </div>
      <Footer footer={props.pitch.footer} />
      <Checks checks={props.pitch.checks} />
    </li>
  );
}

interface ApproveSeveralProps {
  project: string;
  pitches: readonly Pitch[];
  /** Hears what was approved and what stays a draft. */
  onDone: (line: string) => void;
}

export function ApproveSeveral(props: ApproveSeveralProps) {
  const pitches = usePitches(() => props.project);
  const [ticked, setTicked] = createSignal<Ticked>({});
  const picked = () =>
    props.pitches.flatMap(({ id }) => {
      const contentHash = ticked()[id];
      return contentHash === undefined ? [] : [{ pitchId: id, contentHash }];
    });
  const approve = mutation({
    run: () => approvePitches({ path: { id: props.project }, body: { pitches: picked() } }),
    onDone: (result) => {
      const names = new Map(props.pitches.map((pitch) => [pitch.id, pitchName(pitch)]));
      setTicked({});
      props.onDone(batchApprovalLine(result, names));
      return pitches.refresh();
    },
  });
  const label = () => {
    if (approve.working()) return text('approving');
    return picked().length > 0 ? text('approveCount', { count: picked().length }) : text('approveTicked');
  };
  return (
    <div class={own.batch}>
      <p class={styles.intro}>{text('approveSeveralNote')}</p>
      <ul class={own.sections}>
        <For each={props.pitches} keyed={(pitch) => pitch.id}>
          {(pitch) => (
            <BatchPitch
              pitch={pitch()}
              ticked={ticked()[pitch().id]}
              disabled={approve.working()}
              onTick={(isTicked) =>
                setTicked((current) => (isTicked ? { ...current, [pitch().id]: pitch().contentHash } : without(current, pitch().id)))
              }
            />
          )}
        </For>
      </ul>
      <div class={styles.actions}>
        <button type="button" class="primary" disabled={picked().length === 0 || approve.working()} onClick={() => approve.start()}>
          {label()}
        </button>
      </div>
      <ErrorMessage error={approve.error()} />
    </div>
  );
}
