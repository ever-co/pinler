// SPDX-License-Identifier: Apache-2.0
// A destination the product could go to, with why it fits, what it still asks, and the entry prepared for it.
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { type DestinationRecommendation, prepareSubmission } from '@ever-pinler/runtime-api-client/api';
import { mutation, useCache } from '@ever-pinler/runtime-data';
import { Link } from '@ever-pinler/kit-ui';
import { useNavigate } from '@solidjs/router';
import type { JSX } from '@solidjs/web';
import { For, Show } from 'solid-js';
import { dayInWords, hasReading, monogramOf, routeLabel, siteFacts, stateLabel } from './labels.ts';
import { entryAddress, keyOf } from './parts.tsx';
import { allProjectsKey } from './projects.ts';
import styles from './submissions.module.css';
import { text } from './texts/texts.ts';

/** Prepares an entry for a destination, then opens it. */
export function prepareEntry(project: () => string, base: () => string) {
  const cache = useCache();
  const navigate = useNavigate();
  // A click after a lost answer sends the key of the first, so the server gives the entry it made then.
  const unanswered = new Map<string, string>();
  return mutation({
    run: (destinationId: string) => {
      const requestKey = unanswered.get(destinationId) ?? crypto.randomUUID();
      unanswered.set(destinationId, requestKey);
      return prepareSubmission({ path: { id: project() }, body: { destinationId }, requestKey });
    },
    onDone: async (submission, destinationId) => {
      unanswered.delete(destinationId);
      await Promise.all([cache.invalidate(keyOf(project())), cache.invalidate(allProjectsKey)]);
      navigate(entryAddress(base(), submission.id));
    },
  });
}

export type Prepare = ReturnType<typeof prepareEntry>;

/** The figures of a destination's site, once one was read. */
function SiteFigures(props: { item: DestinationRecommendation }) {
  return (
    <Show when={props.item.siteMetrics && hasReading(props.item.siteMetrics) ? props.item.siteMetrics : undefined}>
      {(metrics) => <p class={styles.figures}>{siteFacts(metrics())}</p>}
    </Show>
  );
}

export function DestinationRow(props: {
  item: DestinationRecommendation;
  base: string;
  prepare: Prepare;
  /** A row inside another part, with a smaller heading. */
  small?: boolean;
  children?: JSX.Element;
}) {
  const preparing = () => props.prepare.working() && props.prepare.input() === props.item.destination.id;
  const name = () => props.item.destination.name;
  return (
    <article class={`plan-item ${styles.item}`}>
      <span class={styles.mark} aria-hidden="true">
        {monogramOf(name())}
      </span>
      <div class={styles.itemBody}>
        <Show when={props.small} fallback={<h3>{name()}</h3>}>
          <h4>{name()}</h4>
        </Show>
        <p class={styles.muted}>{routeLabel(props.item.destination)}</p>
        <ul class={styles.reasons}>
          <For each={props.item.reasons}>{(reason) => <li>{reason}</li>}</For>
          <For each={props.item.eligibility.unmet}>
            {(rule) => (
              <li class={styles.unmet}>
                {rule.reason}
                <Show when={rule.qualifiesOn}>{(day) => <> {text('qualifiesFrom', { day: dayInWords(day()) })}</>}</Show>
              </li>
            )}
          </For>
        </ul>
        <SiteFigures item={props.item} />
        {props.children}
      </div>
      <div class={styles.itemControls}>
        <Show
          when={props.item.submission}
          fallback={
            <ForEditors>
              <button
                type="button"
                class="text-button"
                disabled={props.prepare.working()}
                onClick={() => props.prepare.start(props.item.destination.id)}
              >
                {preparing() ? text('preparing') : text('prepareEntry')}
              </button>
            </ForEditors>
          }
        >
          {(entry) => (
            <Link class="text-link" href={entryAddress(props.base, entry().id)}>
              {text('openEntry', { state: stateLabel(entry().state) })}
            </Link>
          )}
        </Show>
      </div>
    </article>
  );
}
