// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { type ChannelView, getVisibilityChannels, getVisibilitySourceFlow } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { safeUrl } from '@ever-pinler/runtime-strings';
import { For, Show } from 'solid-js';
import type { createFilters } from './filters.tsx';
import { kindLabel } from './kinds.ts';
import { WideTable } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const percent = new Intl.NumberFormat('en', { style: 'percent', maximumFractionDigits: 0 });

type Asked = ReturnType<ReturnType<typeof createFilters>['asked']>;

function ChannelRow(props: { row: ChannelView }) {
  return (
    <tr>
      <th scope="row">{props.row.kind ? kindLabel(props.row.kind) : text('allSources')}</th>
      <td class={styles.amount}>{numbers.format(props.row.citations)}</td>
      <For each={props.row.named}>
        {(share) => (
          <td class={[styles.amount, props.row.few && styles.muted]}>{percent.format(share)}</td>
        )}
      </For>
    </tr>
  );
}

/** Which kinds of sources stand behind the answers that name each company, beside all sources. */
export function Channels(props: { project: string; asked: Asked }) {
  const found = query(() => ({
    key: ['visibility', 'sources', props.project, 'channels', props.asked],
    read: (signal) => getVisibilityChannels({ path: { id: props.project }, query: props.asked, signal }),
    keepPrevious: true,
  }));
  return (
    <section class="panel" aria-labelledby="visibility-channels">
      <h2 id="visibility-channels" class={styles.heading}>{text('channelsTitle')}</h2>
      <p class={styles.hint}>{text('channelsNote')}</p>
      <ErrorMessage error={found.error()} />
      <Show when={found.data()} fallback={<Show when={!found.error()}><LoadingRows label={text('channelsLoading')} rows={3} /></Show>}>
        {(channels) => (
          <>
            <WideTable label={text('channelList')}>
              <table class={styles.slots}>
                <thead>
                  <tr>
                    <th scope="col">{text('column.kind')}</th>
                    <th scope="col" class={styles.amount}>{text('column.citations')}</th>
                    <For each={channels().companies}>{(company) => <th scope="col" class={styles.amount}>{company.name}</th>}</For>
                  </tr>
                </thead>
                <tbody>
                  <ChannelRow row={channels().all} />
                  <For each={channels().kinds}>{(row) => <ChannelRow row={row} />}</For>
                </tbody>
              </table>
            </WideTable>
            <Show when={channels().allCompetitors >= channels().companies.length}>
              <p class={styles.hint}>{text('channelsMost', { shown: numbers.format(channels().companies.length - 1), all: numbers.format(channels().allCompetitors) })}</p>
            </Show>
            <Show when={channels().kinds.some((row) => row.few)}>
              <p class={styles.hint}>{text('channelsFew')}</p>
            </Show>
          </>
        )}
      </Show>
    </section>
  );
}

/** The way from each engine to the parts and pages of one domain. */
export function Flow(props: { project: string; domain: string; asked: Asked; titles: ReadonlyMap<string, string> }) {
  const found = query(() => ({
    key: ['visibility', 'source-flow', props.project, props.domain, props.asked],
    read: (signal) => getVisibilitySourceFlow({ path: { id: props.project, domain: props.domain }, query: props.asked, signal }),
  }));
  return (
    <>
      <ErrorMessage error={found.error()} />
      <Show when={found.data()?.mostCitedOnly}>
        <p class={styles.hint}>{text('flowMostCited')}</p>
      </Show>
      <Show when={found.data()?.sections.length ? found.data() : undefined} fallback={<Show when={!found.error() && !found.data()}><LoadingRows label={text('flowLoading')} rows={2} /></Show>}>
        {(flow) => (
          <WideTable label={text('flowOf', { domain: props.domain })}>
            <table class={styles.slots}>
              <thead>
                <tr>
                  <th scope="col">{text('column.siteSection')}</th>
                  <For each={flow().engines}>{(engine) => <th scope="col" class={styles.amount}>{props.titles.get(engine.route) ?? engine.route}</th>}</For>
                  <th scope="col" class={styles.searches}>{text('column.topPages')}</th>
                </tr>
              </thead>
              <tbody>
                <For each={flow().sections}>
                  {(section) => (
                    <tr>
                      <th scope="row">{section.section === '/' ? text('frontPages') : section.section}</th>
                      <For each={section.byEngine}>{(citations) => <td class={styles.amount}>{numbers.format(citations)}</td>}</For>
                      <td class={styles.searches}>
                        <ul class={styles.flowPages}>
                          <For each={section.pages}>
                            {(page) => (
                              <li>
                                <Show when={safeUrl(page.url)} fallback={page.title ?? page.url}>
                                  {(url) => (
                                    <a class="text-link" href={url()} target="_blank" rel="noopener noreferrer">
                                      {page.title ?? page.url}
                                    </a>
                                  )}
                                </Show>
                              </li>
                            )}
                          </For>
                          <Show when={section.allPages > section.pages.length}>
                            <li class={styles.muted}>{text('morePages', { count: section.allPages - section.pages.length, number: numbers.format(section.allPages - section.pages.length) })}</li>
                          </Show>
                        </ul>
                      </td>
                    </tr>
                  )}
                </For>
              </tbody>
            </table>
          </WideTable>
        )}
      </Show>
    </>
  );
}
