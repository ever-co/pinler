// SPDX-License-Identifier: Apache-2.0
// Headlines Pinler suggests from the keyword research of the project. A person schedules or declines each.
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { Empty, ErrorMessage, LoadingRows, ProjectLink } from '@ever-pinler/kit-ui';
import { ApiError, readAll } from '@ever-pinler/runtime-api-client';
import {
  type ContentHeadline,
  declineContentHeadline,
  listContentHeadlines,
  scheduleContentHeadline,
  suggestContentHeadlines,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import styles from '../content.module.css';
import { keys } from '../keys.ts';
import { evidenceLine, suggestionsResult } from '../lib/headlines.ts';
import { usePlanRefresh } from '../refresh.ts';
import { text } from '../texts/texts.ts';

/** The project has no finished keyword research to suggest from. */
const noResearch = 409;

const decisions = { schedule: scheduleContentHeadline, decline: declineContentHeadline };
type Decision = keyof typeof decisions;

interface RowProps {
  headline: ContentHeadline;
  waiting: boolean;
  onDecide: (decision: Decision) => void;
}

function SuggestionRow(props: RowProps) {
  return (
    <li class={styles.entry}>
      <div class={styles.about}>
        <h3>{props.headline.headline}</h3>
        <p class={styles.facts}>{evidenceLine(props.headline.evidence) ?? props.headline.slug}</p>
      </div>
      <ForEditors>
        <div class={styles.actions}>
          <button type="button" disabled={props.waiting} onClick={() => props.onDecide('schedule')}>
            {text('schedule')}
          </button>
          <button type="button" class="text-button" disabled={props.waiting} onClick={() => props.onDecide('decline')}>
            {text('decline')}
          </button>
        </div>
      </ForEditors>
    </li>
  );
}

export function Suggestions(props: { project: string; base: string }) {
  const refresh = usePlanRefresh(() => props.project);
  const list = query(() => {
    const path = { id: props.project };
    return {
      key: keys.suggested(props.project),
      read: (signal) => readAll((page) => listContentHeadlines({ path, query: { state: 'suggested', ...page }, signal })),
    };
  });
  const suggest = mutation({
    run: () => suggestContentHeadlines({ path: { id: props.project }, body: {} }),
    onDone: refresh,
  });
  const decide = mutation({
    run: ({ id, decision }: { id: string; decision: Decision }) =>
      decisions[decision]({ path: { id: props.project, headlineId: id } }),
    onDone: refresh,
  });
  const needsResearch = () => {
    const error = suggest.error();
    return error instanceof ApiError && error.status === noResearch;
  };
  return (
    <section class="panel" aria-labelledby="content-suggestions-title">
      <div class="panel-title">
        <h2 id="content-suggestions-title">{text('suggestionsTitle')}</h2>
        <ForEditors>
          <button type="button" disabled={suggest.working()} onClick={() => suggest.start()}>
            {suggest.working() ? text('suggesting') : text('suggest')}
          </button>
        </ForEditors>
      </div>
      <ErrorMessage error={list.error() ?? suggest.error() ?? decide.error()} />
      <Show when={needsResearch()}>
        <p>
          <ProjectLink base={props.base} route="research">
            {text('startResearch')}
          </ProjectLink>
        </p>
      </Show>
      <Show when={suggest.answer()}>
        {(result) => (
          <p class="muted" role="status">
            {suggestionsResult(result())}
          </p>
        )}
      </Show>
      <Show when={list.loading()}>
        <LoadingRows label={text('loadingSuggestions')} rows={3} />
      </Show>
      <Show when={list.data()?.length === 0}>
        <Empty title={text('noSuggestion')} icon="pen-line">
          <ForEditors first>
            <p>{text('noSuggestionNote')}</p>
          </ForEditors>
        </Empty>
      </Show>
      <Show when={list.data()?.length}>
        <ul class={styles.entries}>
          <For each={list.data() ?? []} keyed={(headline) => headline.id}>
            {(headline) => (
              <SuggestionRow
                headline={headline()}
                waiting={decide.working()}
                onDecide={(decision) => decide.start({ id: headline().id, decision })}
              />
            )}
          </For>
        </ul>
      </Show>
    </section>
  );
}
