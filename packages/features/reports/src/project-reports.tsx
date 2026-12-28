// SPDX-License-Identifier: Apache-2.0
// The reports over what the project's own runs stored: questions grouped as a report says, each with the evidence behind
// it. A report comes from a definition, so a new one shows here without a change.
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ErrorMessage, Link, LoadingRows, NativeSelect, PageState } from '@ever-pinler/kit-ui';
import { readAll } from '@ever-pinler/runtime-api-client';
import {
  type Definition,
  type Evidence,
  type GroupView,
  getProjectReport,
  listProjectReports,
} from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createSignal, For, Show } from 'solid-js';
import { CoverageBars } from './coverage.tsx';
import { Pager } from './pager.tsx';
import styles from './project-reports.module.css';
import { text } from './texts/texts.ts';

const groupsAtOnce = 20;
const evidenceAtOnce = 3;
const usualReport = 'answer-topic-gaps';

/** One answer, with a link to each finding of its run that shows why it is here. The page of a run counts from 1. */
function EvidenceRow(props: { evidence: Evidence; base: string }) {
  const run = () => `${props.base}/runs/${encodeURIComponent(props.evidence.runId)}#finding-`;
  const place = (index: number) => `${run()}${index + 1}`;
  return (
    <li class={styles.row}>
      <span>
        {props.evidence.engine ?? text('unreportedEngine')} <span class={styles.muted}>{displayTime(props.evidence.recordedAt)}</span>
      </span>
      <span class={styles.links}>
        <Link class="text-link" href={place(props.evidence.answerIndex)}>
          {text('answerEvidence')}
        </Link>
        <Show when={props.evidence.coverageIndex !== null}>
          <Link class="text-link" href={place(props.evidence.coverageIndex ?? 0)}>
            {text('sourceCoverage')}
          </Link>
        </Show>
        <Show when={props.evidence.citationIndex !== null}>
          <Link class="text-link" href={place(props.evidence.citationIndex ?? 0)}>
            {text('citationFrom', { host: props.evidence.citationHost ?? '' })}
          </Link>
        </Show>
      </span>
    </li>
  );
}

function Group(props: { group: GroupView; project: string; report: string; base: string }) {
  const [offset, setOffset] = createSignal(0);
  // The first page came with the group, so only the later ones are read.
  const later = query(() => ({
    key: ['reports', props.report, props.project, 'evidence', props.group.key, offset()],
    read: (signal) =>
      getProjectReport({
        path: { id: props.project, reportId: props.report },
        query: { group: props.group.key, evidenceLimit: evidenceAtOnce, evidenceOffset: offset() },
        signal,
      }),
    when: offset() > 0,
  }));
  const evidence = () => (offset() > 0 ? later.data()?.groups[0]?.evidence : props.group.evidence);
  const facts = () => [props.group.engine, text('eligibleSamples', { count: props.group.samples })].filter(Boolean).join(' · ');
  return (
    <article class={styles.group}>
      <div>
        <h3>{props.group.question}</h3>
        <p class={styles.muted}>{facts()}</p>
      </div>
      <ErrorMessage error={later.error()} />
      <Show when={offset() > 0 && later.loading()}>
        <LoadingRows label={text('loadingEvidence')} rows={evidenceAtOnce} />
      </Show>
      <Show when={evidence()}>
        {(rows) => (
          <ul class={styles.rows}>
            <For each={rows()}>{(row) => <EvidenceRow evidence={row} base={props.base} />}</For>
          </ul>
        )}
      </Show>
      <Show when={props.group.samples > evidenceAtOnce}>
        <Pager
          label={text('evidencePages', { question: props.group.question })}
          offset={offset()}
          size={evidenceAtOnce}
          total={props.group.samples}
          previous={text('previousEvidence')}
          next={text('nextEvidence')}
          onMove={setOffset}
        />
      </Show>
    </article>
  );
}

function Report(props: { definition: Definition; project: string; base: string }) {
  const [offset, setOffset] = createSignal(0);
  const report = query(() => ({
    key: ['reports', props.definition.id, props.project, 'groups', offset()],
    read: (signal) =>
      getProjectReport({
        path: { id: props.project, reportId: props.definition.id },
        query: { limit: groupsAtOnce, offset: offset(), evidenceLimit: evidenceAtOnce },
        signal,
      }),
  }));
  return (
    <section class={`panel ${styles.report}`} aria-labelledby="report-title">
      <div>
        <h2 id="report-title" class={styles.title}>
          {props.definition.title}
        </h2>
        <p class={styles.muted}>{props.definition.description}</p>
      </div>
      <ErrorMessage error={report.error()} />
      <Show when={report.loading()}>
        <LoadingRows label={text('loadingReport')} rows={6} />
      </Show>
      <Show when={report.data()}>
        {(found) => (
          <>
            <Show when={found().totalGroups > 0} fallback={<PageState state="nothing_yet" title={text('noGroups')} />}>
              <div>
                <For each={found().groups} keyed={(group) => group.key}>
                  {(group) => <Group group={group()} project={props.project} report={props.definition.id} base={props.base} />}
                </For>
              </div>
            </Show>
            <Show when={found().totalGroups > groupsAtOnce}>
              <Pager
                label={text('groupPages')}
                offset={offset()}
                size={groupsAtOnce}
                total={found().totalGroups}
                previous={text('previousGroups')}
                next={text('nextGroups')}
                onMove={setOffset}
              />
            </Show>
            <CoverageBars level={3} coverage={found().coverage} title={text('questionCoverage')} note={text('questionCoverageNote')} />
          </>
        )}
      </Show>
    </section>
  );
}

export default function ProjectReports(props: SectionProps) {
  const [picked, setPicked] = createSignal(usualReport);
  const definitions = query(() => ({
    key: ['reports', 'definitions', props.project.id],
    read: (signal) =>
      readAll(async (page) => (await listProjectReports({ path: { id: props.project.id }, query: page, signal })).reports),
  }));
  const choices = () => (definitions.data() ?? []).map(({ id, title }) => ({ value: id, label: title }));
  const shown = () => definitions.data()?.find(({ id }) => id === picked()) ?? definitions.data()?.[0];
  return (
    <div class={styles.page}>
      <Show when={choices().length > 1}>
        <label class={styles.pick} for="report">
          {text('chooseReport')}
          <NativeSelect id="report" value={shown()?.id ?? ''} choices={choices()} onPick={setPicked} />
        </label>
      </Show>
      <ErrorMessage error={definitions.error()} />
      <Show when={definitions.loading()}>
        <LoadingRows label={text('loadingCatalog')} rows={6} />
      </Show>
      <Show when={shown()?.id} keyed>
        {(id) => (
          <Show when={definitions.data()?.find((one) => one.id === id)}>
            {(definition) => <Report definition={definition()} project={props.project.id} base={props.base} />}
          </Show>
        )}
      </Show>
    </div>
  );
}
