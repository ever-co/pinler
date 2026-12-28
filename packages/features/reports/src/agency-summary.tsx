// SPDX-License-Identifier: Apache-2.0
// The counts of an agency report, as its agency and the holder of its link see them. An approval can end at any moment,
// so nothing stays on the screen after a read that was refused, and a file is read anew before it is saved.
import { downloadFile, ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import type { AgencyCoverage } from '@ever-pinler/runtime-api-client/api';
import { type Key, mutation, query } from '@ever-pinler/runtime-data';
import type { JSX } from '@solidjs/web';
import { createEffect, createSignal, Show } from 'solid-js';
import { lastPage, mostSources, sourcesAtOnce } from './agency.ts';
import styles from './coverage.module.css';
import { CoverageBars, SourceList } from './coverage.tsx';
import { Pager } from './pager.tsx';
import { text } from './texts/texts.ts';

export interface AgencySummaryProps {
  /** The name of what is read, without the page. */
  name: Key;
  read: (limit: number, offset: number, signal?: AbortSignal) => Promise<AgencyCoverage>;
  /** What stands there once the report cannot be opened any more. Any other failure keeps its own words. */
  gone?: string;
  /** The page has nothing but these counts, so to take them along is its main action. */
  isWholePage?: boolean;
  heading: (title: string | undefined) => JSX.Element;
}

/** The server has no such report for this reader. Being busy or out of reach says nothing about the report. */
const isGone = (error: unknown) => error instanceof ApiError && error.status === 404;

export function AgencySummary(props: AgencySummaryProps) {
  const [offset, setOffset] = createSignal(0);
  const summary = query(() => ({
    key: [...props.name, offset()],
    read: (signal) => props.read(sourcesAtOnce, offset(), signal),
    freshFor: 0,
  }));
  const save = mutation({
    run: () => props.read(mostSources, 0),
    onDone: (found) => downloadFile('agency-citation-coverage.json', JSON.stringify(found, null, 2), 'application/json'),
    onFailed: (error) => {
      if (isGone(error)) summary.readAgain();
    },
  });
  const shown = () => (summary.succeeded() ? summary.data() : undefined);
  const failure = () => {
    const error = summary.error() ?? save.error();
    return props.gone && isGone(error) ? new Error(props.gone) : error;
  };
  function refresh() {
    save.reset();
    summary.readAgain();
  }
  createEffect(
    () => shown()?.totalSources,
    (total) => {
      if (total !== undefined && offset() > 0 && offset() >= total) setOffset(lastPage(total, sourcesAtOnce));
    },
  );
  return (
    <>
      <div class={styles.top}>
        {props.heading(shown()?.title)}
        <div class={styles.buttons}>
          <button type="button" disabled={summary.reading()} onClick={refresh}>
            {text('refreshCoverage')}
          </button>
          <Show when={shown()}>
            <button type="button" class={props.isWholePage && 'primary'} disabled={save.working()} onClick={() => save.start()}>
              {text('downloadCounts')}
            </button>
          </Show>
        </div>
      </div>
      <ErrorMessage error={failure()} />
      <Show when={summary.loading()}>
        <LoadingRows label={text('loadingCoverage')} rows={8} />
      </Show>
      <Show when={shown()}>
        {(found) => (
          <>
            <CoverageBars
              coverage={found().coverage}
              title={text('approvedSources', { count: found().totalSources })}
              note={text('wholeHistory')}
              level={props.isWholePage ? 2 : 3}
            />
            <SourceList sources={found().sources} />
            <Show when={found().totalSources > sourcesAtOnce}>
              <Pager
                label={text('sourcePages')}
                offset={offset()}
                size={sourcesAtOnce}
                total={found().totalSources}
                previous={text('previousSources')}
                next={text('nextSources')}
                onMove={setOffset}
              />
            </Show>
          </>
        )}
      </Show>
    </>
  );
}
