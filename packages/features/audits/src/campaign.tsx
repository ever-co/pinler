// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { type Column, DataTable } from '@ever-pinler/kit-table';
import { ErrorMessage, Link } from '@ever-pinler/kit-ui';
import { type CampaignItem, getAuditCampaign } from '@ever-pinler/runtime-api-client/audits';
import { query } from '@ever-pinler/runtime-data';
import { useParams, useSearchParams } from '@solidjs/router';
import type { JSX } from '@solidjs/web';
import { createSignal, createUniqueId, Show } from 'solid-js';
import styles from './audits.module.css';
import { AuditChanges } from './changes.tsx';
import { type AuditDates, DateFilter } from './dates.tsx';
import { AuditLink } from './history.tsx';
import { countOf, nameOf, pressed, RunState, shortId } from './parts.tsx';
import { text } from './texts/texts.ts';

const pageSize = 10;

type Filters = {
  from?: string;
  to?: string;
};

type Counted = 'comparablePages' | 'newlyReported' | 'noLongerReported' | 'unknown';

/** A count of the comparison of an audit: blank without one, "Unknown" when the comparison could not count it. */
function changeCount(item: CampaignItem, counted: Counted): JSX.Element {
  if (!item.comparison) return '';
  const value = item.comparison[counted];
  if (value === null || value === undefined) return <span class={styles.muted}>{text('unknown')}</span>;
  return countOf(value);
}

/** Every audit with the scope of one audit, each against the completed audit before it. */
export default function Campaign(props: SectionProps) {
  const params = useParams<{ crawl: string }>();
  const [search, setSearch] = useSearchParams<Filters>();
  const [offset, setOffset] = createSignal(0);
  const [chosen, setChosen] = createSignal<CampaignItem>();
  const headingId = createUniqueId();
  const chosenId = createUniqueId();
  const anchor = () => params.crawl ?? '';
  const dates = (): AuditDates => ({ from: search.from || undefined, to: search.to || undefined });
  const campaign = query(() => ({
    key: ['audits', 'campaign', props.project.id, anchor(), dates(), offset()],
    read: (signal) =>
      getAuditCampaign({
        path: { id: props.project.id },
        query: { anchorRunId: anchor(), ...dates(), limit: pageSize, offset: offset() },
        signal,
      }),
    keepPrevious: true,
  }));
  function applyDates(next: AuditDates) {
    setOffset(0);
    setChosen(undefined);
    setSearch({ from: next.from, to: next.to });
  }
  function compare(item: CampaignItem) {
    setChosen(item);
    // The comparison stands below the table: its heading takes the focus, as the old page did, so it is in view.
    requestAnimationFrame(() => document.getElementById(chosenId)?.focus());
  }
  const historyHref = () => {
    const kept = new URLSearchParams();
    if (search.from) kept.set('from', search.from);
    if (search.to) kept.set('to', search.to);
    return `${props.base}/audit-history/history${kept.size > 0 ? `?${kept.toString()}` : ''}`;
  };
  const counted = (id: Counted, label: string, hidden = false): Column<CampaignItem> => ({
    id,
    label,
    value: (item) => item.comparison?.[id] ?? null,
    kind: 'number',
    hidden,
    cell: (item) => changeCount(item, id),
  });
  const columns: Column<CampaignItem>[] = [
    {
      id: 'audit',
      label: text('auditAndCoverage'),
      value: (item) => item.createdAt,
      always: true,
      cell: (item) => (
        <span class={styles.scopeCell}>
          <AuditLink class="row-title" base={props.base} id={item.runId} createdAt={item.createdAt} />
          <span class={styles.runCoverage}>
            <RunState status={item.status} />
            {nameOf('coverage', item.coverage)}
          </span>
          <Show
            when={item.comparison}
            fallback={<span class={styles.muted}>{item.status === 'completed' ? text('noEarlierAudit') : text('needsCompleted')}</span>}
          >
            <span class={styles.runActions}>
              <button type="button" class="text-button" aria-pressed={pressed(chosen()?.runId === item.runId)} onClick={() => compare(item)}>
                {text('compareFindings')}
              </button>
            </span>
          </Show>
        </span>
      ),
    },
    { id: 'inspected', label: text('inspected'), value: (item) => item.inspectedPages ?? null, kind: 'number' },
    { id: 'findings', label: text('findings'), value: (item) => item.findingCount ?? null, kind: 'number' },
    counted('newlyReported', text('newlyReported')),
    counted('noLongerReported', text('noLongerReported')),
    counted('comparablePages', text('comparablePages'), true),
    counted('unknown', text('unverified'), true),
  ];
  return (
    <div class={styles.page}>
      <div class={styles.top}>
        <Link class="text-link" href={historyHref()}>
          {text('backToHistory')}
        </Link>
      </div>
      <ErrorMessage error={campaign.error()} />
      <section class={`panel ${styles.stack}`} aria-labelledby={headingId}>
        <div>
          <h2 id={headingId} class={styles.heading}>
            {text('campaignAudits')}
          </h2>
          <Show when={campaign.data()}>
            {(found) => (
              <p class={styles.scopeLine}>
                <span>{nameOf('method', found().scope.discovery)}</span>
                <span class={styles.address}>{found().scope.startUrl}</span>
              </p>
            )}
          </Show>
        </div>
        <Show when={campaign.data()}>
          {(found) => (
            <details class={styles.formula}>
              <summary>{text('campaignScope')}</summary>
              <dl class={`metadata ${styles.pair}`}>
                <div>
                  <dt>{text('referenceAudit')}</dt>
                  <dd>
                    <span class={styles.runId}>{shortId(anchor())}</span>
                  </dd>
                </div>
                <div>
                  <dt>{text('pageLimit')}</dt>
                  <dd>{found().scope.pageLimit === null || found().scope.pageLimit === undefined ? text('unknown') : countOf(found().scope.pageLimit ?? 0)}</dd>
                </div>
                <Show when={found().scope.sitemapUrl}>
                  {(sitemap) => (
                    <div>
                      <dt>{text('sitemap')}</dt>
                      <dd class={styles.address}>{sitemap()}</dd>
                    </div>
                  )}
                </Show>
              </dl>
            </details>
          )}
        </Show>
        <p class={styles.muted}>{text('campaignNote')}</p>
        <DateFilter dates={dates()} onApply={applyDates} />
        <DataTable
          label={text('campaignAudits')}
          fileName="campaign"
          rows={campaign.data()?.items ?? []}
          columns={columns}
          rowId={(item) => item.runId}
          loading={campaign.loading()}
          empty={text('noCampaignAudits')}
          paging={{ offset: offset(), limit: pageSize, hasMore: campaign.data()?.hasMore, reading: campaign.previous(), onOffset: setOffset }}
        />
      </section>
      <Show when={chosen()} keyed>
        {(item) => (
          <Show when={item.comparison}>
            {(comparison) => (
              <>
                <section class={`panel ${styles.stack}`} aria-labelledby={chosenId}>
                  <h2 id={chosenId} class={styles.heading} tabindex="-1">
                    {text('selectedComparison')}
                  </h2>
                  <dl class={`metadata ${styles.pair}`}>
                    <div>
                      <dt>{text('baselineAudit')}</dt>
                      <dd>
                        <AuditRef base={props.base} id={comparison().baselineRunId} createdAt={baselineMoment(campaign.data()?.items, comparison().baselineRunId)} />
                      </dd>
                    </div>
                    <div>
                      <dt>{text('currentAudit')}</dt>
                      <dd>
                        <AuditLink base={props.base} id={item.runId} createdAt={item.createdAt} />
                      </dd>
                    </div>
                  </dl>
                </section>
                <AuditChanges base={props.base} project={props.project.id} baseline={comparison().baselineRunId} current={item.runId} />
              </>
            )}
          </Show>
        )}
      </Show>
    </div>
  );
}

/** An audit as a link, with its date when the page knows it and only the start of its id otherwise. */
function AuditRef(props: { base: string; id: string; createdAt?: string }) {
  return (
    <Show
      when={props.createdAt}
      fallback={
        <Link href={`${props.base}/audit-history?crawl=${encodeURIComponent(props.id)}`}>
          <span class={styles.runId}>{shortId(props.id)}</span>
        </Link>
      }
    >
      {(createdAt) => <AuditLink base={props.base} id={props.id} createdAt={createdAt()} />}
    </Show>
  );
}

/** When the baseline of a comparison began, when it is on the page shown. */
function baselineMoment(items: readonly CampaignItem[] | undefined, id: string) {
  return items?.find((item) => item.runId === id)?.createdAt;
}
