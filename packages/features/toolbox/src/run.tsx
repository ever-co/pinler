// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { downloadFile, ErrorMessage, Icon } from '@ever-pinler/kit-ui';
import { useParams } from '@solidjs/router';
import { Show } from 'solid-js';
import { csvOf, jsonOf, type Row, rowsOf } from './file.ts';
import { timeOf } from './parts.tsx';
import { RunView, readRun } from './result.tsx';
import { text } from './texts/texts.ts';
import styles from './toolbox.module.css';

/** One run: its result, why it failed or found nothing, what it cost, and its result as a file. */
export default function Run(props: SectionProps) {
  const params = useParams<{ run: string }>();
  const run = readRun(() => params.run);
  const saveJson = (result: unknown) => downloadFile(`run-${params.run}.json`, jsonOf(result), 'application/json');
  const saveCsv = (rows: readonly Row[]) => downloadFile(`run-${params.run}.csv`, csvOf(rows), 'text/csv;charset=utf-8');
  return (
    <div class={styles.page}>
      <ErrorMessage error={run.error()} />
      <Show when={run.data()}>
        {(found) => (
          <section class="panel" aria-labelledby="run-title">
            <h2 class={styles.title} id="run-title">
              {found().tool}
            </h2>
            <p class={styles.meta}>
              {text('keptUntil', { day: timeOf(found().keepUntil) })}
              <Show when={found().job}>{(job) => <> · {job()}</>}</Show>
            </p>
            <RunView run={found()} base={props.base} />
            <Show when={found().state === 'found'}>
              <div class={styles.buttons}>
                <Show when={rowsOf(found().result)}>
                  {(rows) => (
                    <button type="button" onClick={() => saveCsv(rows())}>
                      <Icon name="arrow-down-to-line" />
                      {text('downloadCsv')}
                    </button>
                  )}
                </Show>
                <button type="button" onClick={() => saveJson(found().result)}>
                  <Icon name="arrow-down-to-line" />
                  {text('downloadJson')}
                </button>
              </div>
            </Show>
          </section>
        )}
      </Show>
    </div>
  );
}
