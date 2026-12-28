// SPDX-License-Identifier: Apache-2.0
/** Measures a site: two research runs, which start only after the person has read what they cost. */
import { sharedKeys } from '@ever-pinler/contract-feature';
import { createMayChange } from '@ever-pinler/contract-feature/view';
import { ErrorMessage } from '@ever-pinler/kit-ui';
import {
  type DestinationSiteMetrics,
  getRun,
  listProviders,
  type OwnSiteFigures,
  priceResearch,
  type Run,
  startRun,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { hasReading, ownSiteNotes, reportSiteNotes } from './labels.ts';
import { measuredCapabilities, measuringProvider, priceOfBoth, priceSentences } from './measure-labels.ts';
import { keyOf } from './parts.tsx';
import styles from './submissions.module.css';
import { text } from './texts/texts.ts';

/** How long to wait before the runs are read again, in milliseconds. */
const pauseBetweenReads = 3000;

const isUnderWay = (run: Run) => run.status === 'queued' || run.status === 'running';

/** The supplier that can measure a site, once the workspace has one, for somebody who may start a run. */
function readMeasurer() {
  const mayChange = createMayChange();
  const providers = query(() => ({ key: [sharedKeys.providers], read: (signal) => listProviders({ signal }), when: mayChange() }));
  return () => (mayChange() ? measuringProvider(providers.data()) : undefined);
}

interface MeasureProps {
  project: string;
  /** The site, with the figures it has already. */
  figures: Pick<DestinationSiteMetrics, 'site' | 'referringDomains' | 'monthlyVisits'>;
}

/** Shows nothing while no supplier of the workspace can measure a site. */
export function MeasureSite(props: MeasureProps) {
  const cache = useCache();
  const site = () => props.figures.site;
  const measured = () => hasReading(props.figures);
  const measurer = readMeasurer();
  const [started, setStarted] = createSignal<readonly string[]>([]);
  const path = () => ({ id: props.project });
  // The two runs get their keys with their price and keep them until both are confirmed or the person cancels: a
  // second click after a failed start gets the same runs back and pays for none of them twice.
  const price = mutation({
    run: async () => {
      const bodies = measuredCapabilities.map((capability) => ({
        providerId: measurer()?.id ?? '',
        capability,
        input: { target: site() },
      }));
      const both = priceOfBoth(await Promise.all(bodies.map((body) => priceResearch({ path: path(), body }))));
      return { both, requests: bodies.map((body) => ({ body, requestKey: crypto.randomUUID() })) };
    },
  });
  const start = mutation({
    run: () => Promise.all((price.answer()?.requests ?? []).map((request) => startRun({ path: path(), ...request }))),
    onDone: (runs) => {
      setStarted(runs.map(({ id }) => id));
      price.reset();
    },
  });
  const runs = query(() => ({
    key: ['site-measurement', props.project, ...started()],
    read: async (signal) => {
      const read = await Promise.all(started().map((runId) => getRun({ path: { id: props.project, runId }, signal })));
      // The figures stand in the ranking, the campaign and the summary, which all begin with this key.
      if (!read.some(isUnderWay)) void cache.invalidate(keyOf(props.project));
      return read;
    },
    when: started().length > 0,
    poll: (found) => (found && !found.some(isUnderWay) ? false : pauseBetweenReads),
  }));
  const isMeasuring = () => started().length > 0 && !runs.error() && (runs.data()?.some(isUnderWay) ?? true);
  const failed = () => runs.data()?.filter((run) => run.status === 'failed') ?? [];
  const label = () => {
    if (price.working()) return text('measurePricing');
    return measured() ? text('measureAgain') : text('measure');
  };
  return (
    <Show when={measurer()}>
      {(supplier) => (
        <div class={styles.measure}>
          <ErrorMessage error={price.error() ?? start.error() ?? runs.error()} />
          <For each={failed()}>
            {(run) => (
              <p class={styles.unmet}>
                {text(run.capability === 'domain' ? 'measureVisitsFailed' : 'measureDomainsFailed', {
                  reason: run.error ?? text('measureNoReason'),
                })}
              </p>
            )}
          </For>
          <Show when={isMeasuring()}>
            <p role="status" class={styles.muted}>
              {text('measuring', { site: site() })}
            </p>
          </Show>
          <Show when={price.answer()}>
            {(priced) => (
              <div role="group" aria-label={text('measurePriceOf', { site: site() })}>
                <p>{text('measureTwoRuns', { site: site(), supplier: supplier().name })}</p>
                <p class={styles.muted}>{priceSentences(priced().both).join(' ')}</p>
                <div class={styles.actions}>
                  <button type="button" disabled={start.working()} onClick={() => start.start()}>
                    {start.working() ? text('measureStarting') : text('measureStart')}
                  </button>
                  <button type="button" class="text-button" disabled={start.working()} onClick={() => price.reset()}>
                    {text('cancel')}
                  </button>
                </div>
              </div>
            )}
          </Show>
          <Show when={!price.answer() && !isMeasuring()}>
            <button
              type="button"
              class="text-button"
              aria-label={price.working() ? undefined : text(measured() ? 'measureSiteAgain' : 'measureSite', { site: site() })}
              disabled={price.working()}
              onClick={() => price.start()}
            >
              {label()}
            </button>
          </Show>
        </div>
      )}
    </Show>
  );
}

/** The figures of the product's own site, with the offer to measure it. Only one who can measure is told to. */
export function OwnSite(props: { project: string; figures: OwnSiteFigures }) {
  const measurer = readMeasurer();
  const notes = () => (measurer() ? ownSiteNotes(props.figures) : reportSiteNotes(props.figures));
  return (
    <Show when={notes().length > 0}>
      <div class={styles.site} role="group" aria-label={text('productSite')}>
        <For each={notes()}>{(note) => <p class={styles.muted}>{note}</p>}</For>
        <MeasureSite project={props.project} figures={{ site: props.figures.site, ...props.figures.latest }} />
      </div>
    </Show>
  );
}
