// SPDX-License-Identifier: Apache-2.0
import type { OwnAnswerProps } from '@ever-pinler/contract-feature';
import { useFrame } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Link } from '@ever-pinler/kit-ui';
import { type Evidence, type GroupView, getProjectReport, type ProjectReport } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { For, Show } from 'solid-js';
import { text } from './texts/texts.ts';

/** The report every installation has. */
const reportId = 'answer-topic-gaps';
const mostGroups = 3;
const count = (value: number) => inBrowserLanguage.number(value);

/** Where the newest answer of a question names a competitor. The page of a run counts its findings from 1. */
function placeOf(base: string, answer: Evidence | undefined): string | undefined {
  if (!answer || answer.citationIndex === null || answer.citationIndex === undefined) return undefined;
  return `${base}/runs/${encodeURIComponent(answer.runId)}#finding-${answer.citationIndex + 1}`;
}

function Gap(props: { group: GroupView; base: string; onFollow: () => void }) {
  const newest = () => props.group.evidence[0];
  const facts = () => [text('qualifyingSamples', { count: props.group.samples }), newest()?.citationHost].filter(Boolean).join(' · ');
  return (
    <li>
      <Show when={placeOf(props.base, newest())} fallback={<strong>{props.group.question}</strong>}>
        {(address) => (
          <Link class="row-title" href={address()} onClick={() => props.onFollow()}>
            {props.group.question}
          </Link>
        )}
      </Show>
      <small>{facts()}</small>
    </li>
  );
}

const heading = ({ groups, totalGroups }: ProjectReport) =>
  totalGroups > 0 ? text('gapsShown', { shown: count(groups.length), total: count(totalGroups) }) : text('noGaps');

/** The buyer questions whose answers cite a competitor and leave the project out, and how many answers cannot tell. */
export default function TopicGaps(props: OwnAnswerProps) {
  const frame = useFrame();
  const report = query(() => ({
    key: ['reports', reportId, props.project.id, mostGroups],
    read: (signal) => getProjectReport({ path: { id: props.project.id, reportId }, query: { limit: mostGroups, evidenceLimit: 1 }, signal }),
  }));
  /** The page of all reports, in a build that has it. */
  const hasPage = () => frame.features().routes.some(({ entry }) => entry.section === 'reports');
  return (
    <>
      <ErrorMessage error={report.error()} />
      <Show when={report.loading()}>
        <p role="status">{text('readingReport')}</p>
      </Show>
      <Show when={report.data()}>
        {(found) => (
          <>
            <p>{heading(found())}</p>
            <Show when={found().groups.length > 0}>
              <ul>
                <For each={found().groups} keyed={(group) => group.key}>
                  {(group) => <Gap group={group()} base={props.base} onFollow={props.onFollow} />}
                </For>
              </ul>
            </Show>
            <p>
              {text('missingLists', { count: count(found().coverage['missing-list']) })}
              <br />
              {text('partialLists', { count: count(found().coverage['partial-list']) })}
            </p>
            <Show when={hasPage()}>
              <Link class="text-link" href={`${props.base}/reports`} onClick={() => props.onFollow()}>
                {text('openGaps')}
              </Link>
            </Show>
          </>
        )}
      </Show>
    </>
  );
}
