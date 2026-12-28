// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, Link } from '@ever-pinler/kit-ui';
import { compareAuditHistory, type FindingChange, type PageChange } from '@ever-pinler/runtime-api-client/audits';
import { query } from '@ever-pinler/runtime-data';
import { createSignal, createUniqueId, For, Show } from 'solid-js';
import styles from './audits.module.css';
import { countOf, nameOf } from './parts.tsx';
import { text } from './texts/texts.ts';

const pageSize = 10;

interface Pair {
  base: string;
  project: string;
  baseline: string;
  current: string;
}

/** Where the issues of one address in one audit stand. */
function evidenceOf(props: Pair, crawl: string, address: string) {
  const search = new URLSearchParams({ crawl, address, change: 'open' });
  return `${props.base}/audit-history/issues?${search.toString()}`;
}

function Finding(props: { pair: Pair; finding: FindingChange; address: string }) {
  return (
    <li>
      <div class={styles.findingHead}>
        <span>{props.finding.title}</span>
        <span class={styles.compared} data-change={props.finding.state}>
          <span aria-hidden="true" />
          {nameOf('compared', props.finding.state)}
        </span>
      </div>
      <Show when={props.finding.reason}>{(reason) => <p class={styles.muted}>{reason()}</p>}</Show>
      <Show when={props.finding.baselineEvidence.length > 0 || props.finding.currentEvidence.length > 0}>
        <p class={styles.evidenceLinks}>
          <Show when={props.finding.baselineEvidence.length > 0}>
            <Link href={evidenceOf(props.pair, props.pair.baseline, props.address)}>
              {text('baselineEvidence')}
            </Link>
          </Show>
          <Show when={props.finding.currentEvidence.length > 0}>
            <Link href={evidenceOf(props.pair, props.pair.current, props.address)}>
              {text('currentEvidence')}
            </Link>
          </Show>
        </p>
      </Show>
    </li>
  );
}

function Address(props: { pair: Pair; page: PageChange }) {
  const bothRead = () => props.page.baseline === 'inspected' && props.page.current === 'inspected';
  return (
    <li class={styles.changedPage}>
      <p class={styles.address}>{props.page.url}</p>
      <Show when={!bothRead()}>
        <p class={styles.crawlLine}>
          {text('seenBaseline', { seen: nameOf('seen', props.page.baseline) })}
          <span class={styles.dot} aria-hidden="true" />
          {text('seenCurrent', { seen: nameOf('seen', props.page.current) })}
        </p>
      </Show>
      <Show
        when={props.page.findings.length > 0}
        fallback={<p class={styles.muted}>{bothRead() ? text('noFindingEither') : text('noFindingCoverage')}</p>}
      >
        <ul class={styles.findings}>
          <For each={props.page.findings}>{(finding) => <Finding pair={props.pair} finding={finding} address={props.page.url} />}</For>
        </ul>
      </Show>
    </li>
  );
}

/** The findings of two audits of the same scope, address by address, ten addresses at a time. */
export function AuditChanges(props: Pair) {
  const [offset, setOffset] = createSignal(0);
  const headingId = createUniqueId();
  const report = query(() => ({
    key: ['audits', 'compare', props.project, props.baseline, props.current, offset()],
    read: (signal) =>
      compareAuditHistory({
        path: { id: props.project, baselineId: props.baseline, currentId: props.current },
        query: { limit: pageSize, offset: offset() },
        signal,
      }),
    keepPrevious: true,
  }));
  const total = () => report.data()?.totalPages ?? 0;
  const shown = () => report.data()?.pages.length ?? 0;
  return (
    <section class={`panel ${styles.changes}`} aria-labelledby={headingId} aria-busy={report.loading() ? 'true' : undefined}>
      <h2 id={headingId} class={styles.heading}>
        {text('pageFindings')}
      </h2>
      <p class={styles.muted}>{text('pageFindingsNote')}</p>
      <ErrorMessage error={report.error()} />
      <Show when={report.data()}>
        {(found) => (
          <>
            <Show when={found().totalPages === 0}>
              <p>{text('noEvidence')}</p>
            </Show>
            <ul class={styles.changedPages}>
              <For each={found().pages}>{(page) => <Address pair={props} page={page} />}</For>
            </ul>
            <Show when={total() > pageSize}>
              <nav class={styles.pager} aria-label={text('findingPages')}>
                <button type="button" class="text-button" disabled={offset() === 0} onClick={() => setOffset(Math.max(0, offset() - pageSize))}>
                  {text('previousPages')}
                </button>
                <span>{text('pagesShown', { first: countOf(offset() + 1), last: countOf(offset() + shown()), total: countOf(total()) })}</span>
                <button type="button" class="text-button" disabled={offset() + pageSize >= total()} onClick={() => setOffset(offset() + pageSize)}>
                  {text('nextPages')}
                </button>
              </nav>
            </Show>
          </>
        )}
      </Show>
    </section>
  );
}
