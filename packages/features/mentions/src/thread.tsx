// SPDX-License-Identifier: Apache-2.0
// What followed a sent pitch: where the thread stands, the replies pasted into it, and the next step it allows.
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { getOutreachThread, type OutreachReply, type OutreachThreadDetail } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { displayTime, safeUrl } from '@ever-pinler/runtime-strings';
import { createUniqueId, For, Show } from 'solid-js';
import { keys } from './keys.ts';
import styles from './mentions.module.css';
import { isFollowUpDue, settableState, threadLine } from './outreach.ts';
import { ByVersion } from './parts.tsx';
import type { Changed } from './pitch-parts.tsx';
import own from './pitches.module.css';
import { text } from './texts/texts.ts';
import { CheckPlacement, PasteReply, PlacementForm, RedirectThread, ThreadDraft, ThreadStateForm } from './thread-forms.tsx';

function Reply(props: { reply: OutreachReply }) {
  return (
    <figure class={own.reply}>
      <figcaption class={styles.small}>{text('theirReply', { time: displayTime(props.reply.receivedAt) })}</figcaption>
      <p class={own.words}>{props.reply.text}</p>
    </figure>
  );
}

function Placement(props: { thread: OutreachThreadDetail; project: string }) {
  const address = () => safeUrl(props.thread.placementUrl ?? undefined);
  return (
    <>
      <Show when={address()}>
        {(link) => (
          <p>
            {text('mentionGoesOn')}{' '}
            <a href={link()} target="_blank" rel="noopener noreferrer">
              {props.thread.placementUrl}
            </a>
            .
          </p>
        )}
      </Show>
      <Show when={props.thread.placementProblem}>{(problem) => <p>{problem()}</p>}</Show>
      <Show when={props.thread.placementUrl}>
        <ForEditors>
          <CheckPlacement project={props.project} thread={props.thread} />
        </ForEditors>
      </Show>
    </>
  );
}

function ThreadBody(props: { project: string; thread: OutreachThreadDetail; onChanged: Changed }) {
  const state = () => props.thread.state;
  // Only an answered thread has somebody who can name another address.
  const isAnswered = () => state() === 'replied' || state() === 'needs-you';
  const canBePlaced = () => state() === 'agreed' || props.thread.placementUrl !== null;
  return (
    <>
      <p class={own.standing}>{threadLine(props.thread)}</p>
      <Show when={state() === 'needs-you' && props.thread.reasons.length > 0}>
        <ul class={own.checks}>
          <For each={props.thread.reasons}>{(reason) => <li>{reason.message}</li>}</For>
        </ul>
      </Show>
      <For each={props.thread.replies} keyed={(reply) => reply.id}>
        {(reply) => <Reply reply={reply()} />}
      </For>
      <ForEditors>
        <Show when={isFollowUpDue(props.thread)}>
          <ThreadDraft project={props.project} thread={props.thread} kind="follow-up" onChanged={props.onChanged} />
        </Show>
        <Show when={state() === 'replied'}>
          <ThreadDraft project={props.project} thread={props.thread} kind="answer" onChanged={props.onChanged} />
        </Show>
        <Show when={isAnswered()}>
          <RedirectThread project={props.project} thread={props.thread} onChanged={props.onChanged} />
        </Show>
        <ByVersion item={props.thread}>
          {(thread) => (
            <Show when={settableState(thread().state)}>
              {(current) => <ThreadStateForm project={props.project} thread={thread()} current={current()} />}
            </Show>
          )}
        </ByVersion>
      </ForEditors>
      <Placement project={props.project} thread={props.thread} />
      <ForEditors>
        <Show when={canBePlaced()}>
          <ByVersion item={props.thread}>{(thread) => <PlacementForm project={props.project} thread={thread()} />}</ByVersion>
        </Show>
        <PasteReply project={props.project} thread={props.thread} />
      </ForEditors>
    </>
  );
}

export function Thread(props: { project: string; thread: string; onChanged: Changed }) {
  const headingId = createUniqueId();
  const thread = query(() => ({
    key: keys.thread(props.project, props.thread),
    read: (signal) => getOutreachThread({ path: { id: props.project, threadId: props.thread }, signal }),
  }));
  return (
    <section class={own.section} aria-labelledby={headingId}>
      <h3 id={headingId}>{text('thread')}</h3>
      <ErrorMessage error={thread.error()} />
      <Show when={thread.loading()}>
        <LoadingRows label={text('loadingThread')} rows={3} />
      </Show>
      <Show when={thread.data()}>{(read) => <ThreadBody project={props.project} thread={read()} onChanged={props.onChanged} />}</Show>
    </section>
  );
}
