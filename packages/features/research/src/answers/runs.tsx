// SPDX-License-Identifier: Apache-2.0
import type { OwnAnswerProps } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Link } from '@ever-pinler/kit-ui';
import { type Brief, createBrief, listRuns, type Run } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { For, Show } from 'solid-js';
import { briefId, briefsKey } from '../keys.ts';
import { isWorking, subjectOf } from '../labels.ts';
import { operationName } from '../names.ts';
import { text } from '../texts/texts.ts';
import { mostNamed, Read } from './read.tsx';

const whileWorking = 3_000;
const nameOf = (run: Run) => subjectOf(run.input) ?? operationName(run.capability);

/** Makes a brief of a run and shows the way to it. */
function PrepareBrief(props: { run: Run; base: string; onFollow: () => void }) {
  const cache = useCache();
  let link: HTMLAnchorElement | undefined;
  const prepare = mutation<void, Brief>({
    run: () => createBrief({ path: { id: props.run.projectId }, body: { runId: props.run.id } }),
    onDone: async () => {
      await cache.invalidate(briefsKey(props.run.projectId));
      requestAnimationFrame(() => link?.focus());
    },
  });
  return (
    <>
      <Show
        when={prepare.answer()}
        fallback={
          <button
            type="button"
            class="text-button"
            disabled={prepare.working()}
            aria-label={text('prepareBriefOf', { name: nameOf(props.run), when: displayTime(props.run.createdAt) })}
            onClick={() => prepare.start()}
          >
            {prepare.working() ? text('preparing') : text('prepareBrief')}
          </button>
        }
      >
        {(brief) => (
          <Link
            class="text-link"
            ref={(element: HTMLAnchorElement) => {
              link = element;
            }}
            href={`${props.base}/briefs#${briefId(brief().id)}`}
            onClick={() => props.onFollow()}
          >
            {text('openPreparedBrief')}
          </Link>
        )}
      </Show>
      <ErrorMessage error={prepare.error()} />
    </>
  );
}

/** The newest runs with the way to their evidence, and a brief of one that is done. */
export default function RunsAnswer(props: OwnAnswerProps) {
  const runs = query(() => ({
    key: ['research', 'runs', props.project.id, 'newest', mostNamed],
    read: (signal) => listRuns({ path: { id: props.project.id }, query: { limit: mostNamed }, signal }),
    poll: (found) => (found?.some((run) => isWorking(run.status)) ? whileWorking : false),
  }));
  return (
    <Read from={runs}>
      {(found) => (
        <Show
          when={found().length > 0}
          fallback={
            <>
              <p>{text('noRunsYet')}</p>
              <ForEditors>
                <Link class="text-link" href={`${props.base}/research`} onClick={() => props.onFollow()}>
                  {text('startResearch')}
                </Link>
              </ForEditors>
            </>
          }
        >
          <p>{text('newestRuns')}</p>
          <ul>
            <For each={found()} keyed={(run) => run.id}>
              {(run) => (
                <li>
                  <Link class="row-title" href={`${props.base}/runs/${run().id}`} onClick={() => props.onFollow()}>
                    {nameOf(run())}
                  </Link>
                  <small>
                    {[operationName(run().capability), text(`state.${run().status}`), displayTime(run().createdAt)].join(' · ')}
                  </small>
                  <Show when={run().status === 'completed'}>
                    <ForEditors>
                      <PrepareBrief run={run()} base={props.base} onFollow={props.onFollow} />
                    </ForEditors>
                  </Show>
                </li>
              )}
            </For>
          </ul>
        </Show>
      )}
    </Read>
  );
}
