// SPDX-License-Identifier: Apache-2.0
import { type OverviewCardProps, sharedKeys } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { BarList } from '@ever-pinler/kit-charts';
import { type Column, DataTable } from '@ever-pinler/kit-table';
import { Empty, ErrorMessage, Link, LoadingRows } from '@ever-pinler/kit-ui';
import { readAll } from '@ever-pinler/runtime-api-client';
import { type AnswerCoverage, type Dashboard, getDashboard, listProviders, listSchedules, type OrganicRank, type SiteAuthority } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { For, Show } from 'solid-js';
import { changeText, countText, measuredLine, scoreText } from './authority.ts';
import { Figure } from './figure.tsx';
import styles from './figures.module.css';
import { dashboardKey } from './keys.ts';
import { rankHref, rankLabel } from './ranks.ts';
import { text } from './texts/texts.ts';

const count = (value: number | undefined) => (value === undefined ? '—' : inBrowserLanguage.number(value));

function Authority(props: { found: SiteAuthority; supplier: string }) {
  const since = (change: number | null | undefined) => text('change', { change: changeText(change) });
  return (
    <>
      <dl class={styles.band}>
        <Figure label={text('authorityScore')} value={scoreText(props.found.latest)} note={since(props.found.change?.rank)} />
        <Figure
          label={text('referringDomains')}
          value={countText(props.found.latest.referringDomains)}
          note={since(props.found.change?.referringDomains)}
        />
      </dl>
      <p class={styles.note}>{measuredLine(props.found, props.supplier)}</p>
    </>
  );
}

/** How many of the known answers hold something, as two numbers and a thin bar. Unknown when no supplier reported it. */
function Share(props: { observed: number; known: number }) {
  const width = () => `${(100 * props.observed) / props.known}%`;
  return (
    <Show when={props.known > 0} fallback={<span class={styles.unknown}>{text('unknown')}</span>}>
      <span class={styles.share}>
        {text('outOf', { value: count(props.observed), whole: count(props.known) })}
        <svg aria-hidden="true">
          <rect class={styles.track} width="100%" height="4" rx="2" />
          <rect class={styles.part} width={width()} height="4" rx="2" />
        </svg>
      </span>
    </Show>
  );
}

function Coverage(props: { rows: readonly AnswerCoverage[]; supplierName: (id: string) => string }) {
  const numbers = () => [text('answersObserved'), text('noAnswerReturned')];
  return (
    <section class="panel" aria-labelledby="answer-coverage-title">
      <div class={styles.head}>
        <h2 id="answer-coverage-title">{text('answerCoverage')}</h2>
        <p class={styles.note}>{text('sharesHint')}</p>
      </div>
      <div class="table-scroll" tabindex="0" role="group" aria-labelledby="answer-coverage-title">
        <table class={styles.coverage} aria-labelledby="answer-coverage-title">
          <thead>
            <tr>
              <th scope="col">{text('engine')}</th>
              <For each={numbers()}>
                {(name) => (
                  <th scope="col" class={styles.number}>
                    {name}
                  </th>
                )}
              </For>
              <th scope="col">{text('brandMentioned')}</th>
              <th scope="col">{text('siteCited')}</th>
            </tr>
          </thead>
          <tbody>
            <For each={props.rows}>
              {(row) => (
                <tr>
                  <th scope="row">
                    {row.engine ?? text('unknownEngine')}
                    <small>
                      {props.supplierName(row.providerId)} · {row.method ?? text('unknownMethod')}
                    </small>
                  </th>
                  <td class={styles.number}>{count(row.samples)}</td>
                  <td class={styles.number}>{count(row.noAnswer)}</td>
                  <td>
                    <Share observed={row.mentioned} known={row.mentionKnown} />
                  </td>
                  <td>
                    <Share observed={row.cited} known={row.citationKnown} />
                  </td>
                </tr>
              )}
            </For>
          </tbody>
        </table>
      </div>
    </section>
  );
}

function Positions(props: { rows: readonly OrganicRank[]; base: string; supplierName: (id: string) => string }) {
  const columns: Column<OrganicRank>[] = [
    { id: 'keyword', label: text('kind.keyword'), value: (rank) => rank.keyword, always: true },
    {
      id: 'latest',
      label: text('latestPosition'),
      value: (rank) => rank.latestPosition,
      kind: 'number',
      cell: (rank) => (
        <Link class="text-link" href={rankHref(props.base, rank)}>
          {rankLabel(rank)}
        </Link>
      ),
    },
    { id: 'best', label: text('bestPosition'), value: (rank) => rank.bestPosition, kind: 'number' },
    { id: 'ranked', label: text('rankedSamples'), value: (rank) => text('outOf', { value: count(rank.rankedSamples), whole: count(rank.samples) }) },
    { id: 'supplier', label: text('source'), value: (rank) => props.supplierName(rank.providerId), kind: 'choice' },
  ];
  return (
    <section class="panel" aria-labelledby="organic-positions-title">
      <div class={styles.head}>
        <h2 id="organic-positions-title">{text('organicPositions')}</h2>
      </div>
      <DataTable
        label={text('organicPositions')}
        fileName="organic-positions"
        rows={props.rows}
        columns={columns}
        rowId={({ providerId, series, keyword }) => JSON.stringify([providerId, series, keyword])}
      />
    </section>
  );
}

function Totals(props: { found: Dashboard | undefined; schedules: number | undefined }) {
  const runs = () => {
    const counts = props.found?.runCounts;
    return counts && counts.queued + counts.running + counts.completed + counts.failed;
  };
  return (
    <dl class={styles.band}>
      <Figure label={text('researchRuns')} value={count(runs())} />
      <Figure label={text('completedRuns')} value={count(props.found?.runCounts.completed)} />
      <Figure label={text('activeSchedules')} value={count(props.schedules)} />
      <Figure label={text('openActions')} value={count(props.found?.recommendationCounts.open)} />
    </dl>
  );
}

/** What the research of a project adds up to, on its overview: its runs, the authority of its site, and what answers and results say. */
export default function FiguresCard(props: OverviewCardProps) {
  const dashboard = query(() => ({
    key: dashboardKey(props.project.id, props.days),
    read: (signal) => getDashboard({ path: { id: props.project.id }, query: { days: props.days }, signal }),
    keepPrevious: true,
  }));
  const schedules = query(() => ({
    key: [sharedKeys.schedules, props.project.id],
    read: (signal) => readAll((page) => listSchedules({ path: { id: props.project.id }, query: page, signal })),
  }));
  const providers = query(() => ({ key: [sharedKeys.providers], read: (signal) => listProviders({ signal }) }));
  const supplierName = (id: string) => providers.data()?.find((found) => found.id === id)?.name ?? id;
  const active = () => schedules.data()?.filter(({ enabled }) => enabled).length;
  const hosts = () => (dashboard.data()?.citationSources ?? []).map(({ host, citations }) => ({ id: host, label: host, value: citations }));
  return (
    <div class={styles.card}>
      <div class={styles.pair}>
        <section class="panel" aria-labelledby="research-figures-title">
          <div class={styles.head}>
            <h2 id="research-figures-title">{text('researchFigures')}</h2>
            <Link class="text-link" href={`${props.base}/actions`}>
              {text('openActionPlan')}
            </Link>
          </div>
          <ErrorMessage error={dashboard.error() ?? schedules.error()} />
          <Totals found={dashboard.data()} schedules={active()} />
        </section>
        <Show when={!dashboard.error()}>
          <section class="panel" aria-labelledby="site-authority-title">
            <div class={styles.head}>
              <h2 id="site-authority-title">{text('siteAuthority')}</h2>
              <ForEditors>
                <Link class="text-link" href={`${props.base}/research`}>
                  {text('measureBacklinks')}
                </Link>
              </ForEditors>
            </div>
            <Show when={dashboard.data()} fallback={<LoadingRows label={text('readingMeasurement')} rows={2} />}>
              {(found) => (
                <Show
                  when={found().authority}
                  fallback={
                    <Empty title={text('noBacklinks')} icon="cable">
                      <ForEditors first>
                        <p>{text('noBacklinksHint')}</p>
                      </ForEditors>
                    </Empty>
                  }
                >
                  {(authority) => <Authority found={authority()} supplier={supplierName(authority().latest.providerId)} />}
                </Show>
              )}
            </Show>
          </section>
        </Show>
      </div>
      <Show when={(dashboard.data()?.answerCoverage.length ?? 0) > 0}>
        <Coverage rows={dashboard.data()?.answerCoverage ?? []} supplierName={supplierName} />
      </Show>
      <Show when={(dashboard.data()?.organicRanks.length ?? 0) > 0}>
        <Positions rows={dashboard.data()?.organicRanks ?? []} base={props.base} supplierName={supplierName} />
      </Show>
      <Show when={hosts().length > 0}>
        <section class="panel">
          <BarList level={2} title={text('citedDomains')} note={text('recordedCitations')} nameLabel={text('source')} updating={dashboard.previous()} items={hosts()} />
        </section>
      </Show>
    </div>
  );
}
