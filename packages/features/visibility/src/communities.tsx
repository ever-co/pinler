// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage } from '@ever-pinler/kit-ui';
import { type CommunityView, listVisibilityCommunities } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { safeUrl } from '@ever-pinler/runtime-strings';
import { For, Show } from 'solid-js';
import type { createFilters } from './filters.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const exactPercent = new Intl.NumberFormat('en', { style: 'percent', maximumFractionDigits: 1 });

type Asked = ReturnType<ReturnType<typeof createFilters>['asked']>;

/** The most cited threads of a community. */
function Threads(props: { community: CommunityView }) {
  const more = () => props.community.allThreads - props.community.threads.length;
  return (
    <Show when={props.community.threads.length > 0} fallback={<span class={styles.muted}>{text('noThreads')}</span>}>
      <ul class={styles.flowPages}>
        <For each={props.community.threads}>
          {(thread) => (
            <li>
              <Show when={safeUrl(thread.url)} fallback={thread.title ?? thread.url}>
                {(url) => (
                  <a class="text-link" href={url()} target="_blank" rel="noopener noreferrer">
                    {thread.title ?? thread.url}
                  </a>
                )}
              </Show>
            </li>
          )}
        </For>
        <Show when={more() > 0}>
          <li class={styles.muted}>{text('moreThreads', { count: more(), number: numbers.format(more()) })}</li>
        </Show>
      </ul>
    </Show>
  );
}

/** The communities of forums the answers cite, with their threads. Nothing shows while no forum is cited. */
export function Communities(props: { project: string; asked: Asked }) {
  const found = query(() => ({
    key: ['visibility', 'sources', props.project, 'communities', props.asked],
    read: (signal) => listVisibilityCommunities({ path: { id: props.project }, query: props.asked, signal }),
    keepPrevious: true,
  }));
  return (
    <>
      <ErrorMessage error={found.error()} />
      <Show when={found.data()?.communities.length ? found.data() : undefined}>
        {(view) => (
          <section class="panel" aria-labelledby="visibility-communities">
            <h2 id="visibility-communities" class={styles.heading}>{text('communitiesTitle')}</h2>
            <p class={styles.hint}>{text('communitiesNote', { share: exactPercent.format(view().share) })}</p>
            <Show when={view().mostCitedOnly}>
              <p class={styles.hint}>{text('forumsMostCited')}</p>
            </Show>
            <Show when={view().allCommunities > view().communities.length}>
              <p class={styles.hint}>{text('mostCitedShown', { shown: numbers.format(view().communities.length), all: numbers.format(view().allCommunities) })}</p>
            </Show>
            <div class={styles.tableBox}>
              <table class={[styles.slots, styles.stacks]}>
                <caption class={styles.offscreen}>{text('communityList')}</caption>
                <thead>
                  <tr>
                    <th scope="col">{text('column.community')}</th>
                    <th scope="col" class={styles.amount}>{text('column.citations')}</th>
                    <th scope="col" class={styles.amount}>{text('column.share')}</th>
                    <th scope="col" class={styles.searches}>{text('column.threads')}</th>
                  </tr>
                </thead>
                <tbody>
                  <For each={view().communities}>
                    {(community) => (
                      <tr>
                        <th scope="row">
                          {community.name ?? text('outsideCommunities')}
                          <span class={styles.engineAnswers}>{community.site}</span>
                        </th>
                        <td class={styles.amount} data-label={text('column.citations')}>{numbers.format(community.citations)}</td>
                        <td class={styles.amount} data-label={text('column.share')}>{exactPercent.format(community.share)}</td>
                        <td class={styles.searches} data-label={text('column.threads')}>
                          <Threads community={community} />
                        </td>
                      </tr>
                    )}
                  </For>
                </tbody>
              </table>
            </div>
          </section>
        )}
      </Show>
    </>
  );
}
