// SPDX-License-Identifier: Apache-2.0
import type { OwnAnswerProps } from '@ever-pinler/contract-feature';
import { Link } from '@ever-pinler/kit-ui';
import { listActions } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { actionsKey } from '../keys.ts';
import { text } from '../texts/texts.ts';
import { mostNamed, Read } from './read.tsx';

/** What the research advises first, each with the run it stands on. */
export default function ActionsAnswer(props: OwnAnswerProps) {
  const actions = query(() => ({
    key: [...actionsKey(props.project.id), 'newest', mostNamed],
    read: (signal) => listActions({ path: { id: props.project.id }, query: { limit: mostNamed }, signal }),
  }));
  return (
    <Read from={actions}>
      {(found) => (
        <>
          <Show when={found().length > 0} fallback={<p>{text('noRecommendationsYet')}</p>}>
            <ul>
              <For each={found()} keyed={(action) => action.id}>
                {(action) => (
                  <li>
                    <Link
                      class="row-title"
                      href={`${props.base}/runs/${action().runId}`}
                      aria-label={text('evidenceFor', { title: action().title })}
                      onClick={() => props.onFollow()}
                    >
                      {action().title}
                    </Link>
                    <small>{[text(`priority.${action().priority}`), text(`action.${action().status}`)].join(' · ')}</small>
                  </li>
                )}
              </For>
            </ul>
          </Show>
          <Link class="text-link" href={`${props.base}/actions`} onClick={() => props.onFollow()}>
            {text('viewActionPlan')}
          </Link>
        </>
      )}
    </Read>
  );
}
