// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { downloadFile, Empty, ErrorMessage, Link, LoadingRows, useFragmentTarget } from '@ever-pinler/kit-ui';
import { readAll } from '@ever-pinler/runtime-api-client';
import { type Brief, listBriefs } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { displayTime } from '@ever-pinler/runtime-strings';
import { createSignal, For, Show } from 'solid-js';
import { briefId, briefsKey } from './keys.ts';
import { Report } from './report.tsx';
import styles from './research.module.css';
import { text } from './texts/texts.ts';

/** Whether the address names the brief, or a finding inside it. */
function isNamed(id: string): boolean {
  const named = window.location.hash.slice(1);
  return named === id || named.startsWith(`${id}-`);
}

function BriefEntry(props: { brief: Brief; base: string }) {
  const id = () => briefId(props.brief.id);
  const [open, setOpen] = createSignal(isNamed(briefId(props.brief.id)));
  const save = () => downloadFile(`research-brief-${props.brief.id}.json`, JSON.stringify(props.brief, null, 2), 'application/json');
  return (
    <article class={`panel ${styles.brief}`} id={id()} tabindex="-1" aria-labelledby={`${id()}-title`}>
      <div class={styles.heading}>
        <h2 class={styles.title} id={`${id()}-title`}>
          {props.brief.title}
        </h2>
        <div class={styles.buttons}>
          <button type="button" class="text-button" onClick={save}>
            {text('downloadBrief')}
          </button>
        </div>
        <ul class={styles.facts}>
          <li>
            <time datetime={props.brief.createdAt}>{displayTime(props.brief.createdAt)}</time>
          </li>
          <li>{text('found', { count: props.brief.observations.length })}</li>
          <li>{text('advised', { count: props.brief.recommendations.length })}</li>
          <li>
            <Link class="text-link" href={`${props.base}/runs/${props.brief.runId}`}>
              {text('sourceRun')}
            </Link>
          </li>
        </ul>
      </div>
      <details open={open()} onToggle={(event) => setOpen(event.currentTarget.open)}>
        <summary>{text('readBrief')}</summary>
        <Show when={open()}>
          <Report
            observations={props.brief.observations}
            recommendations={props.brief.recommendations}
            fileName={`research-brief-${props.brief.id}`}
            of={`${id()}-`}
            inside
          />
        </Show>
      </details>
    </article>
  );
}

/** The briefs of a project: the evidence of a run kept as it was when the brief was made, to read or hand on. */
export default function Briefs(props: SectionProps) {
  const briefs = query(() => ({
    key: briefsKey(props.project.id),
    read: (signal) => readAll((page) => listBriefs({ path: { id: props.project.id }, query: page, signal })),
  }));
  useFragmentTarget('brief-', () => briefs.data());
  return (
    <div class={styles.page}>
      <ErrorMessage error={briefs.error()} />
      <Show when={briefs.loading()}>
        <LoadingRows label={text('loadingBriefs')} rows={4} />
      </Show>
      <Show when={briefs.succeeded() && briefs.data()?.length === 0}>
        <Empty title={text('noBriefs')} icon="book-open">
          <ForEditors first>
            <p>{text('noBriefsHint')}</p>
          </ForEditors>
          <Link class="button-link" href={`${props.base}/runs`}>
            {text('viewHistory')}
          </Link>
        </Empty>
      </Show>
      <For each={briefs.data() ?? []}>{(brief) => <BriefEntry brief={brief} base={props.base} />}</For>
    </div>
  );
}
