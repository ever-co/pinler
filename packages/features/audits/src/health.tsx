// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { BarList, LineChart, StatTile } from '@ever-pinler/kit-charts';
import { Empty, ErrorMessage, Link } from '@ever-pinler/kit-ui';
import {
  type CrawlView,
  type HealthPoint,
  pauseCrawl,
  resumeCrawl,
  type SiteHealth,
  stopCrawl,
} from '@ever-pinler/runtime-api-client/audits';
import { mutation, useCache } from '@ever-pinler/runtime-data';
import { useNavigate, useSearchParams } from '@solidjs/router';
import { createMemo, For, onSettled, Show } from 'solid-js';
import styles from './audits.module.css';
import { CrawlLine, CrawlState, countOf, dateOf, nameOf, readHealth } from './parts.tsx';
import { text } from './texts/texts.ts';

const dayOf = (moment: string) => moment.slice(0, 10);

/**
 * One place for each day a crawl ended, with the health of the last crawl of that day. Crawls come every few days, so
 * an axis of every day would show dots between gaps and never the line from one crawl to the next.
 */
function healthByCrawl(trend: readonly HealthPoint[]) {
  const lastOfDay = new Map(trend.map((point) => [dayOf(point.at), point]));
  const points = [...lastOfDay.values()];
  return { days: points.map((point) => dayOf(point.at)), values: points.map((point) => point.health ?? null) };
}

function Tiles(props: { health: SiteHealth; last: CrawlView }) {
  const before = () => props.health.trend.at(-2);
  const against = text('crawlBefore');
  return (
    <section class="tiles" aria-label={text('measures')}>
      <StatTile label={text('health')} value={props.last.health ?? null} before={before()?.health ?? null} against={against} change="plain" />
      <StatTile label={text('pagesRead')} value={props.last.pages} before={before()?.pages} against={against} />
      <StatTile label={text('errors')} value={props.last.errors} before={before()?.errors} against={against} change="plain" better="down" />
      <StatTile label={text('warnings')} value={props.last.warnings} before={before()?.warnings} against={against} change="plain" better="down" />
      <StatTile label={text('notices')} value={props.last.notices} before={before()?.notices} against={against} change="plain" better="neither" />
    </section>
  );
}

function Groups(props: { health: SiteHealth; base: string }) {
  const items = () =>
    props.health.groups
      .filter((group) => group.errors + group.warnings > 0)
      .map((group) => ({
        id: group.group,
        label: nameOf('group', group.group),
        value: group.errors + group.warnings,
        href: `${props.base}/audit-history/issues?group=${encodeURIComponent(group.group)}`,
        detail: text('groupDetail', { errors: group.errors, warnings: group.warnings }),
      }))
      .sort((one, other) => other.value - one.value);
  return (
    <BarList level={2} title={text('groupsTitle')} note={text('groupsNote')} nameLabel={text('group')} items={items()} empty={text('noIssues')} />
  );
}

function Crawls(props: { health: SiteHealth; base: string }) {
  const recent = () => [...props.health.trend].reverse().slice(0, 8);
  return (
    <section class="panel">
      <h2 class={styles.heading}>{text('crawls')}</h2>
      <table class={styles.crawls}>
        <thead>
          <tr>
            <th scope="col">{text('started')}</th>
            <th scope="col" class={styles.number}>{text('pagesRead')}</th>
            <th scope="col" class={styles.number}>{text('health')}</th>
          </tr>
        </thead>
        <tbody>
          <For each={recent()}>
            {(point) => (
              <tr>
                <th scope="row">
                  <Link class="row-title" href={`${props.base}/audit-history/issues?crawl=${point.crawl}`}>
                    {dateOf(point.at)}
                  </Link>
                </th>
                <td class={styles.number}>{countOf(point.pages)}</td>
                <td class={styles.number}>{point.health ?? ''}</td>
              </tr>
            )}
          </For>
        </tbody>
      </table>
      <details>
        <summary>{text('formula')}</summary>
        <p class={styles.formula}>{props.health.formula}</p>
      </details>
    </section>
  );
}

/** The crawl under way, with what a person can do about it. */
function Running(props: { crawl: CrawlView }) {
  const cache = useCache();
  const settle = () => cache.invalidate(['audits']);
  const pause = mutation({ run: (crawlId: string) => pauseCrawl({ path: { crawlId } }), onSettled: settle });
  const resume = mutation({ run: (crawlId: string) => resumeCrawl({ path: { crawlId } }), onSettled: settle });
  const stop = mutation({ run: (crawlId: string) => stopCrawl({ path: { crawlId } }), onSettled: settle });
  const working = () => pause.working() || resume.working() || stop.working();
  return (
    <section class={styles.running} aria-label={text('running', { start: props.crawl.start })}>
      <div>
        <p class={styles.runningTitle}>
          {text('running', { start: props.crawl.start })}
          <CrawlState state={props.crawl.state} />
        </p>
        <p class={styles.muted}>{text('runningCount', { pages: countOf(props.crawl.pages), most: countOf(props.crawl.plan.mostPages) })}</p>
        <progress max={props.crawl.plan.mostPages} value={props.crawl.pages} aria-label={text('pagesRead')} />
      </div>
      <ForEditors>
        <div class={styles.buttons}>
          <Show when={props.crawl.state === 'running'}>
            <button type="button" disabled={working()} onClick={() => pause.start(props.crawl.id)}>
              {text('pause')}
            </button>
          </Show>
          <Show when={props.crawl.state === 'paused'}>
            <button type="button" disabled={working()} onClick={() => resume.start(props.crawl.id)}>
              {text('resume')}
            </button>
          </Show>
          <Show when={props.crawl.state !== 'stopping'}>
            <button type="button" disabled={working()} onClick={() => stop.start(props.crawl.id)}>
              {text('stop')}
            </button>
          </Show>
        </div>
      </ForEditors>
      <ErrorMessage error={pause.error() ?? resume.error() ?? stop.error()} />
    </section>
  );
}

function Measured(props: { health: SiteHealth; last: CrawlView; base: string }) {
  const trend = createMemo(() => healthByCrawl(props.health.trend));
  const period = () => ({
    count: trend().days.length,
    from: dateOf(`${trend().days[0]}T00:00:00Z`),
    to: dateOf(`${trend().days.at(-1)}T00:00:00Z`),
  });
  return (
    <>
      <Tiles health={props.health} last={props.last} />
      <section class="panel">
        <LineChart
          level={2}
          title={text('healthTitle')}
          note={text('healthNote', period())}
          size="large"
          area
          end={100}
          printTable
          days={trend().days}
          series={[{ id: 'health', label: text('health'), values: trend().values }]}
        />
      </section>
      <div class={styles.split}>
        <section class="panel">
          <Groups health={props.health} base={props.base} />
        </section>
        <Crawls health={props.health} base={props.base} />
      </div>
    </>
  );
}

/** The history of the audits stood at this address once: a saved view or a campaign it names opens on its page. */
function useOldAddress(base: () => string) {
  const navigate = useNavigate();
  const [search] = useSearchParams<{ view?: string; campaign?: string }>();
  onSettled(() => {
    const kept = new URLSearchParams(window.location.search);
    if (search.campaign) {
      kept.delete('campaign');
      const after = kept.size > 0 ? `?${kept.toString()}` : '';
      navigate(`${base()}/audit-history/campaign/${encodeURIComponent(search.campaign)}${after}`, { replace: true });
      return;
    }
    if (search.view) navigate(`${base()}/audit-history/history?${kept.toString()}`, { replace: true });
  });
}

/** How healthy the site is, how that went, and where its problems are. */
export default function Health(props: SectionProps) {
  useOldAddress(() => props.base);
  const health = readHealth(() => props.project.id);
  return (
    <div class={styles.page}>
      <ErrorMessage error={health.error()} />
      <Show when={health.data()}>
        {(found) => (
          <>
            <Show when={found().running}>{(crawl) => <Running crawl={crawl()} />}</Show>
            <Show
              when={found().last}
              fallback={
                <Show when={!found().running}>
                  <Empty title={text('noCrawl')} icon="files">
                    <ForEditors first>
                      <p>{text('noCrawlNote')}</p>
                      <Link class="button-link primary" href={`${props.base}/audit-history/new`}>
                        {text('startCrawl')}
                      </Link>
                    </ForEditors>
                  </Empty>
                </Show>
              }
            >
              {(last) => (
                <>
                  <div class={styles.top}>
                    <CrawlLine crawl={last()} />
                    <Show when={!found().running}>
                      <ForEditors>
                        <Link class="button-link" href={`${props.base}/audit-history/new`}>
                          {text('newCrawl')}
                        </Link>
                      </ForEditors>
                    </Show>
                  </div>
                  <Measured health={found()} last={last()} base={props.base} />
                </>
              )}
            </Show>
          </>
        )}
      </Show>
    </div>
  );
}
