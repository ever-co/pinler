// SPDX-License-Identifier: Apache-2.0
// One prospect: why it is one, what a reading of it found, and what a person decides about it.
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Link } from '@ever-pinler/kit-ui';
import { checkProspect, type Prospect, type ProspectReason, updateProspect } from '@ever-pinler/runtime-api-client/api';
import { mutation, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { focusWhenShown } from './focus.ts';
import { keys } from './keys.ts';
import styles from './mentions.module.css';
import { movedLine, prospectLines, prospectName, type ProspectState, reasonLabel, stateLabel } from './prospects.ts';
import { Reading } from './reading.tsx';
import { SkipForm } from './skip-form.tsx';
import { text } from './texts/texts.ts';

function Reasons(props: { reasons: readonly ProspectReason[]; base: string }) {
  return (
    <ul class={styles.reasons} aria-label={text('whyProspect')}>
      <For each={props.reasons}>
        {(reason) => (
          <li>
            <span class={styles.kind}>{reasonLabel(reason.kind)}</span>
            <span>{reason.detail}</span>
            <Show when={reason.runId}>
              {(run) => (
                <Link class="text-link" href={`${props.base}/runs/${run()}`}>
                  {text('evidence')}
                </Link>
              )}
            </Show>
          </li>
        )}
      </For>
    </ul>
  );
}

interface DecisionsProps {
  state: ProspectState;
  readLabel: string;
  working: boolean;
  onRead: () => void;
  onState: (state: ProspectState) => void;
  onSkip: () => void;
  focusSkip: boolean;
}

/** What can be done about a prospect, by its state: only an open one is shortlisted, any other can be reopened. */
function Decisions(props: DecisionsProps) {
  const isOpen = () => props.state === 'open';
  return (
    <div class={styles.actions}>
      <button type="button" class="quiet" disabled={props.working} onClick={() => props.onRead()}>
        {props.readLabel}
      </button>
      <Show when={isOpen()}>
        <button type="button" class="quiet" disabled={props.working} onClick={() => props.onState('shortlisted')}>
          {text('shortlist')}
        </button>
      </Show>
      <Show when={props.state !== 'skipped'}>
        <button
          type="button"
          class="text-button"
          ref={focusWhenShown(() => props.focusSkip)}
          disabled={props.working}
          onClick={() => props.onSkip()}
        >
          {text('skip')}
        </button>
      </Show>
      <Show when={!isOpen()}>
        <button type="button" class="text-button" disabled={props.working} onClick={() => props.onState('open')}>
          {text('reopen')}
        </button>
      </Show>
    </div>
  );
}

function ProspectHead(props: { prospect: Prospect }) {
  return (
    <div class={styles.head}>
      <a class="row-title" href={props.prospect.address} target="_blank" rel="noopener noreferrer" title={props.prospect.address}>
        {prospectName(props.prospect)}
      </a>
      <Show when={props.prospect.site}>
        <span class={styles.tag}>{text('wholeSite')}</span>
      </Show>
      <Show when={props.prospect.state === 'shortlisted'}>
        <span class={styles.tag}>{stateLabel('shortlisted')}</span>
      </Show>
    </div>
  );
}

interface RowProps {
  project: string;
  base: string;
  prospect: Prospect;
  /** The state of the prospect changed, so it left the list in view. */
  onMoved: (line: string) => void;
}

interface Change {
  state: ProspectState;
  skipReason?: string;
}

export function ProspectRow(props: RowProps) {
  const cache = useCache();
  const [skipping, setSkipping] = createSignal(false);
  const [cancelled, setCancelled] = createSignal(false);
  const place = () => ({ id: props.project, prospectId: props.prospect.id });
  const read = mutation({
    run: () => checkProspect({ path: place() }),
    onDone: () => cache.invalidate(keys.prospects(props.project)),
  });
  const update = mutation({
    run: (change: Change) => updateProspect({ path: place(), body: change }),
    onDone: (saved, change) => {
      setSkipping(false);
      props.onMoved(movedLine(saved));
      // Skipping a prospect also closes its pitch.
      if (change.state === 'skipped') void cache.invalidate(keys.pitches(props.project));
      return cache.invalidate(keys.prospects(props.project));
    },
  });
  const readLabel = () => {
    if (read.working()) return text('reading');
    if (props.prospect.reading) return text('readAgain');
    return props.prospect.site ? text('readSite') : text('readPage');
  };
  const lines = () => (props.prospect.reading ? prospectLines(props.prospect.reading, props.prospect.address) : []);
  function openSkip() {
    setCancelled(false);
    setSkipping(true);
  }
  function cancelSkip() {
    setCancelled(true);
    setSkipping(false);
  }
  return (
    <li class={styles.entry}>
      <div class={styles.about}>
        <ProspectHead prospect={props.prospect} />
        <Reasons reasons={props.prospect.reasons} base={props.base} />
        <Show when={props.prospect.state === 'skipped' && props.prospect.skipReason}>
          {(reason) => <p class={styles.facts}>{text('skippedBecause', { reason: reason() })}</p>}
        </Show>
        <Reading lines={lines()} checkedAt={props.prospect.reading?.checkedAt} />
        <Show when={skipping()}>
          <SkipForm
            example={text('whySkipExample')}
            label={text('skipIt')}
            working={update.working()}
            onSkip={(skipReason) => update.start({ state: 'skipped', skipReason })}
            onCancel={cancelSkip}
          />
        </Show>
      </div>
      <ForEditors>
        <Show when={!skipping()}>
          <Decisions
            state={props.prospect.state}
            readLabel={readLabel()}
            working={read.working() || update.working()}
            onRead={() => read.start()}
            onState={(state) => update.start({ state })}
            onSkip={openSkip}
            focusSkip={cancelled()}
          />
        </Show>
      </ForEditors>
      <ErrorMessage error={read.error() ?? update.error()} />
    </li>
  );
}
