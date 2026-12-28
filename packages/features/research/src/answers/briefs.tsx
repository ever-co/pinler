// SPDX-License-Identifier: Apache-2.0
import type { OwnAnswerProps } from '@ever-pinler/contract-feature';
import { Link } from '@ever-pinler/kit-ui';
import { listBriefs } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { For, Show } from 'solid-js';
import { briefId, briefsKey } from '../keys.ts';
import { text } from '../texts/texts.ts';
import { mostNamed, Read } from './read.tsx';

/** The newest briefs of a project. */
export default function BriefsAnswer(props: OwnAnswerProps) {
  const briefs = query(() => ({
    key: [...briefsKey(props.project.id), 'newest', mostNamed],
    read: (signal) => listBriefs({ path: { id: props.project.id }, query: { limit: mostNamed }, signal }),
  }));
  return (
    <Read from={briefs}>
      {(found) => (
        <Show
          when={found().length > 0}
          fallback={
            <>
              <p>{text('noBriefsPrepared')}</p>
              <Link class="text-link" href={`${props.base}/runs`} onClick={() => props.onFollow()}>
                {text('viewRuns')}
              </Link>
            </>
          }
        >
          <p>{text('newestBriefs')}</p>
          <ul>
            <For each={found()} keyed={(brief) => brief.id}>
              {(brief) => (
                <li>
                  <Link class="row-title" href={`${props.base}/briefs#${briefId(brief().id)}`} onClick={() => props.onFollow()}>
                    {brief().title}
                  </Link>
                  <small>{displayTime(brief().createdAt)}</small>
                </li>
              )}
            </For>
          </ul>
        </Show>
      )}
    </Read>
  );
}
