// SPDX-License-Identifier: Apache-2.0
import { type SectionProps, sharedKeys } from '@ever-pinler/contract-feature';
import { createMayChange, ForEditors } from '@ever-pinler/contract-feature/view';
import { downloadFile, Empty, ErrorMessage, Link, LoadingRows, toCsv } from '@ever-pinler/kit-ui';
import { createBrief, getRun, listProviders, type Run } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { useNavigate, useParams } from '@solidjs/router';
import { For, Show } from 'solid-js';
import { Comparison } from './comparison.tsx';
import { fileRowsOf, pairsOf } from './findings.ts';
import { briefId, briefsKey } from './keys.ts';
import { costText, durationOf, isWorking, subjectOf } from './labels.ts';
import { operationName } from './names.ts';
import { Pairs } from './pairs.tsx';
import { Report } from './report.tsx';
import styles from './research.module.css';
import { text } from './texts/texts.ts';

const whileWorking = 1_500;

/** Who was asked for what, when, and at what cost, as one quiet line. */
function Facts(props: { run: Run; supplier: string }) {
  const duration = () => durationOf(props.run);
  const facts = () => [
    `${props.supplier} · ${operationName(props.run.capability)}`,
    text('startedAt', { when: displayTime(props.run.createdAt) }),
    ...(duration() ? [text('took', { duration: duration() ?? '' })] : []),
    ...(props.run.cost ? [text('costOf', { cost: costText(props.run.cost) })] : []),
    ...(props.run.scheduleId ? [text('fromSchedule')] : []),
  ];
  return (
    <ul class={styles.facts} aria-label={text('facts')}>
      <For each={facts()}>{(fact) => <li>{fact}</li>}</For>
    </ul>
  );
}

function RunInput(props: { input: Run['input'] }) {
  const pairs = () => pairsOf(props.input);
  return (
    <Show when={pairs().length > 0}>
      <details>
        <summary>{text('input')}</summary>
        <Pairs pairs={pairs()} />
      </details>
    </Show>
  );
}

function Found(props: { run: Run; base: string; again: string }) {
  const mayChange = createMayChange();
  return (
    <Show
      when={props.run.observations.length > 0}
      fallback={
        <Empty title={text('noObservations')} icon="search">
          <ForEditors>
            <Link class="button-link" href={props.again}>
              {text('runAgain')}
            </Link>
          </ForEditors>
        </Empty>
      }
    >
      <Report
        observations={props.run.observations}
        recommendations={props.run.recommendations}
        fileName={`research-observations-${props.run.id}`}
        source={mayChange() ? { project: props.run.projectId, base: props.base, run: props.run.id } : undefined}
      />
    </Show>
  );
}

/** One run: what was asked of which supplier, what it found, and what to do about it with the findings behind each step. */
export default function RunPage(props: SectionProps) {
  const params = useParams<{ run: string }>();
  const cache = useCache();
  const navigate = useNavigate();
  const detail = query(() => ({
    key: [sharedKeys.run, props.project.id, params.run],
    read: (signal) => getRun({ path: { id: props.project.id, runId: params.run }, signal }),
    poll: (run, error) => (!error && (!run || isWorking(run.status)) ? whileWorking : false),
  }));
  const providers = query(() => ({ key: [sharedKeys.providers], read: (signal) => listProviders({ signal }) }));
  const supplierOf = (run: Run) => providers.data()?.find(({ id }) => id === run.providerId)?.name ?? run.providerId;
  const prepare = mutation({
    run: (run: Run) => createBrief({ path: { id: props.project.id }, body: { runId: run.id } }),
    onDone: async (brief) => {
      await cache.invalidate(briefsKey(props.project.id));
      navigate(`${props.base}/briefs#${briefId(brief.id)}`);
    },
  });
  const again = (run: Run) => `${props.base}/research?run=${encodeURIComponent(run.id)}`;
  const save = (run: Run) => downloadFile(`research-observations-${run.id}.csv`, toCsv(fileRowsOf(run)), 'text/csv;charset=utf-8');
  return (
    <div class={styles.page}>
      <Link class={`text-link ${styles.back}`} href={`${props.base}/runs`}>
        {text('history')}
      </Link>
      <ErrorMessage error={detail.error()} />
      <Show when={detail.loading()}>
        <LoadingRows label={text('loadingEvidence')} rows={4} />
      </Show>
      <Show when={detail.data()}>
        {(run) => (
          <>
            <div class={styles.heading}>
              <h2 class={styles.title}>{subjectOf(run().input) ?? operationName(run().capability)}</h2>
              <div class={styles.buttons}>
                <Show when={run().observations.length > 0}>
                  <button type="button" class="text-button" onClick={() => save(run())}>
                    {text('download')}
                  </button>
                </Show>
                <ForEditors>
                  <Show when={run().status === 'completed'}>
                    <button type="button" class="text-button" disabled={prepare.working()} onClick={() => prepare.start(run())}>
                      {prepare.working() ? text('preparing') : text('prepareBrief')}
                    </button>
                  </Show>
                  <Link class="button-link" href={again(run())}>
                    {text('runAgain')}
                  </Link>
                </ForEditors>
              </div>
              <Facts run={run()} supplier={supplierOf(run())} />
              <RunInput input={run().input} />
              <Show when={run().status === 'completed'}>
                <Comparison run={run()} />
              </Show>
            </div>
            <ErrorMessage error={prepare.error()} />
            <Show when={isWorking(run().status)}>
              <p role="status" class="notice">
                {text('inProgress')}
              </p>
            </Show>
            <Show when={run().error}>{(why) => <ErrorMessage error={new Error(why())} />}</Show>
            <Show when={run().status === 'completed'}>
              <Found run={run()} base={props.base} again={again(run())} />
            </Show>
          </>
        )}
      </Show>
    </div>
  );
}
