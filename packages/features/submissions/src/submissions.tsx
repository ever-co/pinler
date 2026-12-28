// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { downloadFile, Empty, ErrorMessage, Link, LoadingRows, toCsv } from '@ever-pinler/kit-ui';
import {
  listDestinationCandidates,
  listFoundDestinations,
  listLinkedLists,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createSignal, For, Show } from 'solid-js';
import { AllProjects } from './all-projects.tsx';
import { ListingBadgePanel } from './badge.tsx';
import { Campaign } from './campaign.tsx';
import { DestinationRow, prepareEntry } from './destinations.tsx';
import {
  citedTimes,
  foundKey,
  newlyFound,
  goalOf,
  linkedFromLabel,
  measuredFor,
  monogramOf,
  type RankingGoal,
  rankingGoals,
  reportRows,
} from './labels.ts';
import { MeasureSite, OwnSite } from './measure.tsx';
import { EntryState, entryAddress, everyReportLine, keyOf, OutLink, readEntries, readProfile, readSummary } from './parts.tsx';
import { ProfilePanel } from './profile-panel.tsx';
import { wholeRanking } from './ranking.ts';
import { ProposeCandidate, Proposals } from './proposals.tsx';
import { Readiness } from './readiness.tsx';
import { ShareReport } from './share.tsx';
import styles from './submissions.module.css';
import { text } from './texts/texts.ts';
import { YourTurn } from './your-turn.tsx';

function SummaryBand(props: { project: string }) {
  const summary = readSummary(() => props.project);
  return (
    <Show when={summary.data()} fallback={<ErrorMessage error={summary.error()} />}>
      {(found) => {
        const counts = () =>
          [
            [text('prepared'), found().prepared],
            [text('needsYou'), found().needsYou],
            [text('sent'), found().sent],
            [text('accepted'), found().accepted],
            [text('listed'), found().listed],
          ] as const;
        return (
          <div>
            <dl class="tiles" aria-label={text('progress')}>
              <For each={counts()}>
                {([label, count]) => (
                  <div>
                    <dt>{label}</dt>
                    <dd>{count}</dd>
                  </div>
                )}
              </For>
            </dl>
            <Show when={found().ownSite}>{(own) => <OwnSite project={props.project} figures={own()} />}</Show>
          </div>
        );
      }}
    </Show>
  );
}

const shownAtFirst = 8;

function Recommendations(props: { project: string; base: string }) {
  const [showAll, setShowAll] = createSignal(false);
  const [goal, setGoal] = createSignal<RankingGoal>('fit');
  const list = query(() => ({
    key: keyOf(props.project, 'recommendations', goal()),
    read: (signal) => wholeRanking(props.project, goal(), signal),
    keepPrevious: true,
  }));
  const prepare = prepareEntry(
    () => props.project,
    () => props.base,
  );
  const items = () => {
    const found = list.data() ?? [];
    return showAll() ? found : found.slice(0, shownAtFirst);
  };
  const noneMeasured = () => {
    const found = list.data() ?? [];
    const anyMeasured = found.some((item) => measuredFor(goal(), item.siteMetrics));
    return goal() !== 'fit' && found.length > 0 && !anyMeasured;
  };
  return (
    <section class="panel">
      <div class="panel-title">
        <h2>{text('whereToList')}</h2>
        <Show when={list.data()}>{(found) => <span class="counter">{text('fitCount', { count: found().length })}</span>}</Show>
      </div>
      <label class={styles.goal}>
        {text('rankBy')}
        <select value={goal()} onChange={(event) => setGoal(goalOf(event.currentTarget.value))}>
          <For each={rankingGoals}>{(value) => <option value={value}>{text(`goal.${value}`)}</option>}</For>
        </select>
      </label>
      <Show when={noneMeasured()}>
        <p class={styles.muted}>{text('noneMeasured')}</p>
      </Show>
      <ErrorMessage error={list.error() ?? prepare.error()} />
      <Show when={list.loading()}>
        <LoadingRows label={text('ranking')} rows={4} />
      </Show>
      <Show when={list.data()?.length === 0}>
        <Empty title={text('noDestination')} icon="search">
          <ForEditors first>
            <p>{text('noDestinationNote')}</p>
          </ForEditors>
        </Empty>
      </Show>
      <div>
        <For each={items()}>
          {(item) => (
            <DestinationRow item={item} base={props.base} prepare={prepare}>
              <Show when={item.siteMetrics}>
                {(metrics) => <MeasureSite project={props.project} figures={metrics()} />}
              </Show>
            </DestinationRow>
          )}
        </For>
      </div>
      <Show when={(list.data()?.length ?? 0) > shownAtFirst}>
        <button type="button" class="text-button" onClick={() => setShowAll((value) => !value)}>
          {showAll() ? text('showTop') : text('showAll', { count: list.data()?.length ?? 0 })}
        </button>
      </Show>
    </section>
  );
}

/** The destinations the weekly look found, read once for both lists of candidates. */
function readFound(project: () => string) {
  return query(() => ({
    key: keyOf(project(), 'found'),
    read: (signal) => listFoundDestinations({ path: { id: project() }, signal }),
  }));
}

/** Marks a candidate the weekly look saw for the first time in the last week. */
function NewMark(props: { fresh: ReadonlySet<string>; kind: 'site' | 'list'; name: string }) {
  return (
    <Show when={props.fresh.has(foundKey(props.kind, props.name))}>
      <span>, {text('newThisWeek')}</span>
    </Show>
  );
}

// Shown only when there is something to review: the person decides which of these sites take listings.
function CitedSites(props: { project: string }) {
  const list = query(() => ({
    key: keyOf(props.project, 'candidates'),
    read: (signal) => listDestinationCandidates({ path: { id: props.project }, query: { limit: 8 }, signal }),
  }));
  const found = readFound(() => props.project);
  const fresh = () => newlyFound(found.data()?.destinations ?? []);
  const nextLook = () => found.data()?.nextLookAt ?? null;
  return (
    <>
      <ErrorMessage error={list.error()} />
      <Show when={list.data()?.length}>
        <section class="panel">
          <div class="panel-title">
            <h2>{text('citedTitle')}</h2>
          </div>
          <p class={styles.muted}>{text('citedNote')}</p>
          <ul class={styles.candidates}>
            <For each={list.data()}>
              {(item) => (
                <li>
                  <span>
                    {text('citedSite', { site: item.site, cited: citedTimes(item.citations) })}
                    <NewMark fresh={fresh()} kind="site" name={item.site} />
                  </span>
                  <ProposeCandidate kind="site" name={item.site} url={`https://${item.site}`} />
                </li>
              )}
            </For>
          </ul>
          <Show when={nextLook()}>{(when) => <p class={styles.nextLook}>{text('nextLook', { when: displayTime(when()) })}</p>}</Show>
        </section>
      </Show>
    </>
  );
}

// Shown only when there is something to review: lists that the lists this project prepared entries for link to.
function LinkedLists(props: { project: string }) {
  const list = query(() => ({
    key: keyOf(props.project, 'lists'),
    read: (signal) => listLinkedLists({ path: { id: props.project }, query: { limit: 8 }, signal }),
  }));
  const found = readFound(() => props.project);
  const fresh = () => newlyFound(found.data()?.destinations ?? []);
  return (
    <>
      <ErrorMessage error={list.error()} />
      <Show when={list.data()?.length}>
        <section class="panel">
          <div class="panel-title">
            <h2>{text('linkedTitle')}</h2>
          </div>
          <p class={styles.muted}>{text('linkedNote')}</p>
          <ul class={styles.candidates}>
            <For each={list.data()}>
              {(item) => (
                <li>
                  <span>
                    <OutLink href={item.url}>{item.repository}</OutLink>, {linkedFromLabel(item.linkedFrom)}
                    <NewMark fresh={fresh()} kind="list" name={item.repository} />
                  </span>
                  <ProposeCandidate kind="list" name={item.repository} url={item.url} />
                </li>
              )}
            </For>
          </ul>
        </section>
      </Show>
    </>
  );
}

/** The part that opens under the title of the submissions panel, one at a time. */
type OpenPart = 'share' | 'badge' | null;

/** Print, download and share the report of every entry, and the public badge. */
function ReportActions(props: {
  project: string;
  downloading: boolean;
  onDownload: () => void;
  open: OpenPart;
  onToggle: (part: 'share' | 'badge') => void;
}) {
  const expanded = (part: OpenPart) => (props.open === part ? 'true' : 'false');
  return (
    <div class={styles.titleActions}>
      <Link class="text-button" href={`/print/submissions/${encodeURIComponent(props.project)}`}>
        {text('printReport')}
      </Link>
      <button type="button" class="text-button" disabled={props.downloading} onClick={() => props.onDownload()}>
        {text('downloadCsv')}
      </button>
      <ForEditors>
        <button type="button" class="text-button" aria-expanded={expanded('share')} onClick={() => props.onToggle('share')}>
          {text('shareReport')}
        </button>
      </ForEditors>
      <button type="button" class="text-button" aria-expanded={expanded('badge')} onClick={() => props.onToggle('badge')}>
        {text('badge')}
      </button>
    </div>
  );
}

function Tracker(props: { project: string; base: string }) {
  const list = readEntries(() => props.project);
  const [open, setOpen] = createSignal<OpenPart>(null);
  const toggle = (part: 'share' | 'badge') => setOpen((current) => (current === part ? null : part));
  const download = mutation({
    run: () => everyReportLine(props.project),
    onDone: (lines) => {
      downloadFile(`submissions-report-${props.project}.csv`, toCsv(reportRows(lines)), 'text/csv;charset=utf-8');
    },
  });
  const hasEntries = () => (list.data()?.length ?? 0) > 0;
  return (
    <section class="panel">
      <div class="panel-title">
        <h2>{text('submissions')}</h2>
        <Show when={hasEntries()}>
          <ReportActions
            project={props.project}
            downloading={download.working()}
            onDownload={() => download.start()}
            open={open()}
            onToggle={toggle}
          />
        </Show>
      </div>
      <Show when={hasEntries() && open() === 'share'}>
        <ShareReport project={props.project} />
      </Show>
      <Show when={hasEntries() && open() === 'badge'}>
        <ListingBadgePanel project={props.project} />
      </Show>
      <ErrorMessage error={list.error() ?? download.error()} />
      <Show when={list.loading()}>
        <LoadingRows label={text('loadingSubmissions')} rows={3} />
      </Show>
      <Show when={list.data()?.length === 0}>
        <Empty title={text('nothingPrepared')} icon="send">
          <ForEditors first>
            <p>{text('nothingPreparedNote')}</p>
          </ForEditors>
        </Empty>
      </Show>
      <For each={list.data()}>
        {(item) => (
          <article class={`plan-item ${styles.item}`} id={`submission-${item.id}`}>
            <span class={styles.mark} aria-hidden="true">
              {monogramOf(item.destination?.name ?? item.destinationId)}
            </span>
            <div class={styles.itemBody}>
              <h3>{item.destination?.name ?? item.destinationId}</h3>
              <p class={styles.line}>
                <EntryState state={item.state} />
                <span>{text('changed', { when: displayTime(item.updatedAt) })}</span>
                <Show when={item.problems.length > 0}>
                  <span>{text('toFix', { count: item.problems.length })}</span>
                </Show>
              </p>
            </div>
            <div class={styles.itemControls}>
              <Link class="text-link" href={entryAddress(props.base, item.id)}>
                {text('review')}
              </Link>
            </div>
          </article>
        )}
      </For>
    </section>
  );
}

/**
 * The submissions of a project. Without a product profile it asks for one first, since every entry is built from it;
 * then come the progress, the destinations that fit, the sites to propose for the catalog and every entry so far.
 */
export default function Submissions(props: SectionProps) {
  const profile = readProfile(() => props.project.id);
  return (
    <div class={styles.page}>
      <Show when={profile.data()} fallback={<ProfilePanel project={props.project.id} profile={profile} />}>
        <SummaryBand project={props.project.id} />
        <Readiness project={props.project.id} />
        <YourTurn project={props.project.id} base={props.base} />
        <Campaign project={props.project.id} base={props.base} />
        <Recommendations project={props.project.id} base={props.base} />
        <CitedSites project={props.project.id} />
        <LinkedLists project={props.project.id} />
        <Proposals />
        <Tracker project={props.project.id} base={props.base} />
        <AllProjects project={props.project.id} />
      </Show>
    </div>
  );
}
