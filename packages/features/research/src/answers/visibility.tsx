// SPDX-License-Identifier: Apache-2.0
import type { OwnAnswerProps } from '@ever-pinler/contract-feature';
import { Link } from '@ever-pinler/kit-ui';
import { type AnswerCoverage, type Dashboard, getDashboard } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { For, Show } from 'solid-js';
import { dashboardKey } from '../keys.ts';
import { rankHref, rankLabel } from '../ranks.ts';
import { text } from '../texts/texts.ts';
import { Read } from './read.tsx';

const days = 30;
const mostEngines = 4;
const mostKeywords = 3;
const count = (value: number) => inBrowserLanguage.number(value);

function runsIn({ runCounts }: Dashboard): string {
  const { completed, running, queued, failed } = runCounts;
  return text('runsInWindow', { completed: count(completed), working: count(running + queued), failed: count(failed) });
}

function coverageOf(row: AnswerCoverage): string {
  const known = text('coverageOf', {
    cited: count(row.cited),
    citationKnown: count(row.citationKnown),
    mentioned: count(row.mentioned),
    mentionKnown: count(row.mentionKnown),
  });
  return row.noAnswer > 0 ? `${known} ${text('withoutAnswer', { count: row.noAnswer })}` : known;
}

/** What the last 30 days of research say: the runs, the answers of each engine, and where keywords stand. */
export default function VisibilityAnswer(props: OwnAnswerProps) {
  const dashboard = query(() => ({
    key: dashboardKey(props.project.id, days),
    read: (signal) => getDashboard({ path: { id: props.project.id }, query: { days }, signal }),
  }));
  const engines = () => dashboard.data()?.answerCoverage.slice(0, mostEngines) ?? [];
  const keywords = () => dashboard.data()?.organicRanks.slice(0, mostKeywords) ?? [];
  return (
    <Read from={dashboard}>
      {(found) => (
        <>
          <p>{runsIn(found())}</p>
          <Show when={engines().length + keywords().length > 0} fallback={<p>{text('nothingMeasured')}</p>}>
            <ul>
              <For each={engines()}>
                {(row) => (
                  <li>
                    <strong>{row.engine ?? text('unknownEngine')}</strong>
                    <small>{coverageOf(row)}</small>
                  </li>
                )}
              </For>
              <For each={keywords()}>
                {(rank) => (
                  <li>
                    <Link
                      class="row-title"
                      href={rankHref(props.base, rank)}
                      aria-label={text('rankEvidenceFor', { keyword: rank.keyword })}
                      onClick={() => props.onFollow()}
                    >
                      {rank.keyword}
                    </Link>
                    <small>
                      {text('rankedIn', { rank: rankLabel(rank), ranked: count(rank.rankedSamples), samples: count(rank.samples) })}
                    </small>
                  </li>
                )}
              </For>
            </ul>
          </Show>
          <Link class="text-link" href={`${props.base}/overview`} onClick={() => props.onFollow()}>
            {text('viewDashboard')}
          </Link>
        </>
      )}
    </Read>
  );
}
