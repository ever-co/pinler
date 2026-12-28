// SPDX-License-Identifier: Apache-2.0
import { type OwnAnswerProps, sharedKeys } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { Link } from '@ever-pinler/kit-ui';
import { listWatch, type Run, type WatchItem } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { AskToRun } from '../ask.tsx';
import { watchId } from '../keys.ts';
import { operationName } from '../names.ts';
import { text } from '../texts/texts.ts';
import { mostNamed, Read } from './read.tsx';

/** A saved check. Its button shows what a run costs; the run starts with the second click. */
function SavedCheck(props: { item: WatchItem; base: string; onFollow: () => void }) {
  const [asked, setAsked] = createSignal(false);
  const [started, setStarted] = createSignal<Run>();
  let opener: HTMLButtonElement | undefined;
  let link: HTMLAnchorElement | undefined;
  function cancel() {
    setAsked(false);
    requestAnimationFrame(() => opener?.focus());
  }
  function show(run: Run) {
    setAsked(false);
    setStarted(run);
    requestAnimationFrame(() => link?.focus());
  }
  return (
    <li>
      <Link class="row-title" href={`${props.base}/watchlist#${watchId(props.item.id)}`} onClick={() => props.onFollow()}>
        {props.item.name}
      </Link>
      <small>{operationName(props.item.capability)}</small>
      <Show when={started()}>
        {(run) => (
          <Link
            class="text-link"
            ref={(element: HTMLAnchorElement) => {
              link = element;
            }}
            href={`${props.base}/runs/${run().id}`}
            onClick={() => props.onFollow()}
          >
            {text('openStartedRun')}
          </Link>
        )}
      </Show>
      <ForEditors>
        <Show when={!asked() && !started()}>
          <button
            type="button"
            class="text-button"
            ref={(element) => {
              opener = element;
            }}
            aria-label={text('runCheck', { name: props.item.name })}
            onClick={() => setAsked(true)}
          >
            {text('run')}
          </button>
        </Show>
      </ForEditors>
      <Show when={asked()}>
        <AskToRun item={props.item} project={props.item.projectId} label={text('confirmRun')} onStarted={show} onCancel={cancel}>
          <p>{text('mayUseCredits')}</p>
        </AskToRun>
      </Show>
    </li>
  );
}

/** The checks a project keeps, each to run from here. */
export default function WatchlistAnswer(props: OwnAnswerProps) {
  const items = query(() => ({
    key: [sharedKeys.watchlist, props.project.id, 'newest', mostNamed],
    read: (signal) => listWatch({ path: { id: props.project.id }, query: { limit: mostNamed }, signal }),
  }));
  return (
    <Read from={items}>
      {(found) => (
        <Show
          when={found().length > 0}
          fallback={
            <>
              <p>{text('noSavedChecks')}</p>
              <ForEditors>
                <Link class="text-link" href={`${props.base}/research`} onClick={() => props.onFollow()}>
                  {text('setUpResearchCheck')}
                </Link>
              </ForEditors>
            </>
          }
        >
          <ul>
            <For each={found()}>{(item) => <SavedCheck item={item} base={props.base} onFollow={props.onFollow} />}</For>
          </ul>
          <Link class="text-link" href={`${props.base}/watchlist`} onClick={() => props.onFollow()}>
            {text('openWatchlist')}
          </Link>
        </Show>
      )}
    </Read>
  );
}
