// SPDX-License-Identifier: Apache-2.0
import type { TabId } from '@ever-pinler/contract-feature';
import { Link } from '@ever-pinler/kit-ui';
import { type CeilingView, getVisibilityStatus, listVisibilityEngines, type RouteStatusView } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { answersLeaving, dayOf, money } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const moment = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' });
const monthName = new Intl.DateTimeFormat('en', { month: 'long', year: 'numeric', timeZone: 'UTC' });

/** `2026-11` as `November 2026`. */
function monthOf(written: string) {
  const [year, month] = written.split('-').map(Number);
  if (!year || !month) return written;
  return monthName.format(Date.UTC(year, month - 1, 1));
}

function ceilingLine(paused: CeilingView) {
  return text('ceilingPaused', { spent: money(paused.spentMicros), ceiling: money(paused.ceilingMicros), month: monthOf(paused.month) });
}

/** What needs the attention of the people who run a project, above every page of the section: answers about to leave, an
 * engine that stopped answering past its grace, and a month whose ceiling paused the checks. A project somebody paused
 * says only that, and which answers leave. Each goes once it is no longer so, and leads to the page where it is acted
 * on, unless that page is `open`. */
export function Notices(props: { project: string; base: string; open?: TabId<'answers'> }) {
  const status = query(() => ({
    key: ['visibility', 'status', props.project],
    read: (signal) => getVisibilityStatus({ path: { id: props.project }, signal }),
  }));
  const engines = query(() => ({
    key: ['visibility', 'engines', props.project],
    read: (signal) => listVisibilityEngines({ path: { id: props.project }, signal }),
  }));
  const paused = () => status.data()?.pausedAt ?? undefined;
  const late = () => (paused() ? [] : (status.data()?.routes ?? []).filter((route) => route.lateSince));
  const ceiling = () => (paused() ? undefined : (status.data()?.ceiling ?? undefined));
  const leaving = () => status.data()?.leaving ?? undefined;
  const titleOf = (route: RouteStatusView) => {
    const found = engines.data()?.engines.find((engine) => engine.plugin === route.plugin && engine.route === route.route);
    return found?.title ?? route.route;
  };
  return (
    <Show when={paused() || late().length > 0 || ceiling() || leaving()}>
      <section class={styles.notices} aria-label={text('notices')}>
        <Show when={leaving()}>
          {(told) => (
            <p class={styles.notice}>
              <span class={styles.noticeDot} aria-hidden="true" />
              <span>{text(told().due ? 'leavingDue' : 'leavingNotice', { answers: answersLeaving(told()), on: dayOf(told().on) })}</span>
              <Show when={props.open !== 'settings'}>
                <Link class="text-link" href={`${props.base}/visibility/settings`}>
                  {text('seeKeeping')}
                </Link>
              </Show>
            </p>
          )}
        </Show>
        <Show when={paused()}>
          {(since) => (
            <p class={styles.notice}>
              <span class={styles.noticeDot} data-quiet="true" aria-hidden="true" />
              <span>{text('pausedNotice', { time: moment.format(new Date(since())) })}</span>
              <Show when={props.open !== 'settings'}>
                <Link class="text-link" href={`${props.base}/visibility/settings`}>
                  {text('resumeInSettings')}
                </Link>
              </Show>
            </p>
          )}
        </Show>
        <For each={late()}>
          {(route) => (
            <p class={styles.notice}>
              <span class={styles.noticeDot} aria-hidden="true" />
              <span>{text('engineLate', { engine: titleOf(route), time: moment.format(new Date(route.lateSince ?? '')) })}</span>
              <Show when={props.open !== 'engines'}>
                <Link class="text-link" href={`${props.base}/visibility/engines`}>
                  {text('seeRouteStatus')}
                </Link>
              </Show>
            </p>
          )}
        </For>
        <Show when={ceiling()}>
          {(paused) => (
            <p class={styles.notice}>
              <span class={styles.noticeDot} aria-hidden="true" />
              <span>{ceilingLine(paused())}</span>
              <Show when={props.open !== 'cost'}>
                <Link class="text-link" href={`${props.base}/visibility/cost`}>
                  {text('seeCost')}
                </Link>
              </Show>
            </p>
          )}
        </Show>
      </section>
    </Show>
  );
}
