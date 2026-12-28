// SPDX-License-Identifier: Apache-2.0
import { type OverviewCardProps, sharedKeys } from '@ever-pinler/contract-feature';
import { Empty, ErrorMessage, Link, LoadingRows, Status } from '@ever-pinler/kit-ui';
import { listProviders, listRuns, type Run } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { For, Show } from 'solid-js';
import styles from './figures.module.css';
import { isWorking, subjectOf } from './labels.ts';
import { operationName } from './names.ts';
import { text } from './texts/texts.ts';

/** How many of the newest runs the overview shows. */
const shownCount = 6;
const whileWorking = 3_000;

function RunEntry(props: { run: Run; base: string; supplier: string }) {
  const operation = () => operationName(props.run.capability);
  const subject = () => subjectOf(props.run.input);
  const source = () => (subject() ? `${props.supplier} · ${operation()}` : props.supplier);
  return (
    <li class={styles.run}>
      <Link class={`row-title ${styles.runName}`} href={`${props.base}/runs/${props.run.id}`}>
        {subject() ?? operation()}
      </Link>
      <span class={styles.runSource}>{source()}</span>
      <Status status={props.run.status} label={text(`state.${props.run.status}`)} />
      <time class={styles.runTime} datetime={props.run.createdAt}>
        {displayTime(props.run.createdAt)}
      </time>
    </li>
  );
}

/** The newest runs of a project on its overview, with their state while they work, and the way to all of them. */
export default function RecentCard(props: OverviewCardProps) {
  const runs = query(() => ({
    key: ['research', 'runs', props.project.id, 'recent'],
    read: (signal) => listRuns({ path: { id: props.project.id }, query: { limit: shownCount }, signal }),
    poll: (found) => (found?.some((run) => isWorking(run.status)) ? whileWorking : false),
  }));
  const providers = query(() => ({ key: [sharedKeys.providers], read: (signal) => listProviders({ signal }) }));
  const supplierName = (id: string) => providers.data()?.find((found) => found.id === id)?.name ?? id;
  return (
    <section class="panel" aria-labelledby="recent-research-title">
      <div class={styles.head}>
        <h2 id="recent-research-title">{text('recentResearch')}</h2>
        <Link class="text-link" href={`${props.base}/runs`}>
          {text('allRuns')}
        </Link>
      </div>
      <ErrorMessage error={runs.error()} />
      <Show when={runs.loading()}>
        <LoadingRows label={text('loadingResearch')} rows={3} />
      </Show>
      <Show when={runs.succeeded() && runs.data()?.length === 0}>
        <Empty title={text('noResearch')} icon="search">
          <p>{text('noResearchHint', { domain: props.project.domain })}</p>
          <Link class="button-link" href={`${props.base}/research`}>
            {text('chooseResearch')}
          </Link>
        </Empty>
      </Show>
      <ul class={styles.runs}>
        <For each={runs.data() ?? []}>{(run) => <RunEntry run={run} base={props.base} supplier={supplierName(run.providerId)} />}</For>
      </ul>
    </section>
  );
}
