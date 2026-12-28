// SPDX-License-Identifier: Apache-2.0
// What a person does in a thread: say where it stands, where the mention goes, and what the other side wrote.
import { ErrorMessage, Field, NativeSelect } from '@ever-pinler/kit-ui';
import {
  checkOutreachPlacement,
  draftOutreachReply,
  type OutreachThreadDetail,
  prepareFollowUp,
  recordOutreachReply,
  redirectOutreachThread,
  updateOutreachThread,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, useCache } from '@ever-pinler/runtime-data';
import { createSignal, untrack } from 'solid-js';
import { keys } from './keys.ts';
import styles from './mentions.module.css';
import {
  placementMaxLength,
  placementValue,
  replyMaxLength,
  type SettableThreadState,
  settableState,
  settableThreadStates,
  threadStateLabel,
} from './outreach.ts';
import type { Changed } from './pitch-parts.tsx';
import own from './pitches.module.css';
import { text } from './texts/texts.ts';

const threadPath = (project: string, thread: string) => ({ id: project, threadId: thread });

interface ThreadProps {
  project: string;
  thread: OutreachThreadDetail;
}

/** Keeps the thread a change answered with, and reads the list again: its rows and the due follow-ups follow from it. */
function useThread(props: ThreadProps) {
  const cache = useCache();
  return (saved: OutreachThreadDetail) => {
    cache.write(keys.thread(props.project, saved.id), saved);
    return cache.invalidate(keys.threads(props.project));
  };
}

/** Opens a draft in the thread, or the one already open there. */
export function ThreadDraft(props: ThreadProps & { kind: 'follow-up' | 'answer'; onChanged: Changed }) {
  const prepare = mutation({
    run: () => {
      const path = threadPath(props.project, props.thread.id);
      return props.kind === 'follow-up' ? prepareFollowUp({ path }) : draftOutreachReply({ path });
    },
    onDone: (pitch) => props.onChanged(pitch, 'row'),
  });
  const label = () => (props.kind === 'follow-up' ? text('prepareFollowUp') : text('draftAnswer'));
  return (
    <div class={own.step}>
      <div class={styles.actions}>
        <button type="button" disabled={prepare.working()} onClick={() => prepare.start()}>
          {prepare.working() ? text('preparing') : label()}
        </button>
      </div>
      <ErrorMessage error={prepare.error()} />
    </div>
  );
}

/** A reply can name another person to write to. The thread ends there and a pitch to the new address opens. */
export function RedirectThread(props: ThreadProps & { onChanged: Changed }) {
  const [recipient, setRecipient] = createSignal('');
  const redirect = mutation({
    run: () => redirectOutreachThread({ path: threadPath(props.project, props.thread.id), body: { recipient: recipient() } }),
    onDone: (pitch) => props.onChanged(pitch, 'row'),
  });
  function submit(event: SubmitEvent) {
    event.preventDefault();
    redirect.start();
  }
  return (
    <div class={own.step}>
      <form class={styles.inline} onSubmit={submit}>
        <Field label={text('anotherAddress')}>
          {(control) => (
            <input
              id={control.id}
              type="email"
              value={recipient()}
              placeholder={text('addressExample')}
              onInput={(event) => setRecipient(event.currentTarget.value)}
            />
          )}
        </Field>
        <button type="submit" disabled={redirect.working() || !recipient().trim()}>
          {redirect.working() ? text('opening') : text('openPitchTo')}
        </button>
      </form>
      <ErrorMessage error={redirect.error()} />
    </div>
  );
}

export function ThreadStateForm(props: ThreadProps & { current: SettableThreadState }) {
  const keep = useThread(props);
  const [state, setState] = createSignal<SettableThreadState>(untrack(() => props.current));
  const save = mutation({
    run: () =>
      updateOutreachThread({ path: threadPath(props.project, props.thread.id), body: { revision: props.thread.revision, state: state() } }),
    onDone: keep,
  });
  function submit(event: SubmitEvent) {
    event.preventDefault();
    save.start();
  }
  return (
    <div class={own.step}>
      <form class={styles.inline} onSubmit={submit}>
        <Field label={text('threadState')}>
          {(control) => (
            <NativeSelect
              id={control.id}
              value={state()}
              choices={settableThreadStates.map((one) => ({ value: one, label: threadStateLabel(one) }))}
              onPick={(value) => setState(settableState(value) ?? props.current)}
            />
          )}
        </Field>
        <button type="submit" disabled={save.working() || state() === props.current}>
          {save.working() ? text('saving') : text('saveState')}
        </button>
      </form>
      <ErrorMessage error={save.error()} />
    </div>
  );
}

/** Where the mention goes. An empty field takes the page out of the thread. */
export function PlacementForm(props: ThreadProps) {
  const keep = useThread(props);
  const [address, setAddress] = createSignal(untrack(() => props.thread.placementUrl ?? ''));
  const save = mutation({
    run: () =>
      updateOutreachThread({
        path: threadPath(props.project, props.thread.id),
        body: { revision: props.thread.revision, placementUrl: placementValue(address()) },
      }),
    onDone: keep,
  });
  function submit(event: SubmitEvent) {
    event.preventDefault();
    save.start();
  }
  return (
    <div class={own.step}>
      <form class={styles.inline} onSubmit={submit}>
        <Field label={text('placement')}>
          {(control) => (
            <input
              id={control.id}
              type="url"
              value={address()}
              maxlength={placementMaxLength}
              placeholder={text('placementExample')}
              onInput={(event) => setAddress(event.currentTarget.value)}
            />
          )}
        </Field>
        <button type="submit" disabled={save.working() || placementValue(address()) === props.thread.placementUrl}>
          {save.working() ? text('saving') : text('savePlacement')}
        </button>
      </form>
      <ErrorMessage error={save.error()} />
    </div>
  );
}

/** Reads the page once: the thread is live when it names the product, and removed when it stopped naming it. */
export function CheckPlacement(props: ThreadProps) {
  const keep = useThread(props);
  const check = mutation({
    run: () => checkOutreachPlacement({ path: threadPath(props.project, props.thread.id) }),
    onDone: keep,
  });
  return (
    <div class={own.step}>
      <div class={styles.actions}>
        <button type="button" class="quiet" disabled={check.working()} onClick={() => check.start()}>
          {check.working() ? text('checking') : text('checkPlacement')}
        </button>
      </div>
      <ErrorMessage error={check.error()} />
    </div>
  );
}

export function PasteReply(props: ThreadProps) {
  const keep = useThread(props);
  const [reply, setReply] = createSignal('');
  const save = mutation({
    run: () => recordOutreachReply({ path: threadPath(props.project, props.thread.id), body: { text: reply() } }),
    onDone: (saved) => {
      setReply('');
      return keep(saved);
    },
  });
  function submit(event: SubmitEvent) {
    event.preventDefault();
    save.start();
  }
  return (
    <form class={own.step} onSubmit={submit}>
      <Field label={text('pasteReply')}>
        {(control) => (
          <textarea
            id={control.id}
            class={styles.prose}
            rows={5}
            value={reply()}
            maxlength={replyMaxLength}
            onInput={(event) => setReply(event.currentTarget.value)}
          />
        )}
      </Field>
      <div class={styles.actions}>
        <button type="submit" disabled={save.working() || !reply().trim()}>
          {save.working() ? text('saving') : text('addReply')}
        </button>
      </div>
      <ErrorMessage error={save.error()} />
    </form>
  );
}
