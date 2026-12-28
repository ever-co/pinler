// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, Link } from '@ever-pinler/kit-ui';
import { type CampaignCopies, copySubmissionCampaign, type ProjectSubmissions } from '@ever-pinler/runtime-api-client/api';
import { mutation, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { campaignBrief, copiedNote, copyButton, entryStages, mostCopies, othersOf } from './all-projects-labels.ts';
import styles from './all-projects.module.css';
import { keyOf } from './parts.tsx';
import { allProjectsKey, readAllProjects } from './projects.ts';
import submissions from './submissions.module.css';
import { text } from './texts/texts.ts';

/** The dot between two facts. It stays with the fact before it, so no line of a narrow screen starts with a dot. */
const dot = '\u00a0· ';

function ProjectRow(props: { line: ProjectSubmissions; current: boolean }) {
  return (
    <li>
      <h3>
        <Link href={`/projects/${encodeURIComponent(props.line.projectId)}/submissions`}>{props.line.name}</Link>
      </h3>
      <p>
        {props.line.domain}
        <Show when={props.current}>{`${dot}${text('thisProject')}`}</Show>
      </p>
      <p>{entryStages(props.line.entries)}</p>
      <p>{campaignBrief(props.line.campaign)}</p>
    </li>
  );
}

/** One report for all the projects of the workspace. It shows once there is more than one project. */
export function AllProjects(props: { project: string }) {
  const overview = readAllProjects();
  const lines = () => overview.data() ?? [];
  return (
    <Show when={lines().length > 1}>
      <section class="panel" aria-labelledby="all-projects-title">
        <div class="panel-title">
          <h2 id="all-projects-title">{text('allProjects')}</h2>
        </div>
        <p class={submissions.intro}>{text('allProjectsIntro')}</p>
        <ErrorMessage error={overview.error()} />
        <ul class={styles.projects} aria-label={text('allProjectsList')}>
          <For each={lines()}>{(line) => <ProjectRow line={line} current={line.projectId === props.project} />}</For>
        </ul>
      </section>
    </Show>
  );
}

/** Copies the campaign to other projects: the same settings and drops, while approvals stay with this product. */
export function CampaignCopy(props: { project: string }) {
  const cache = useCache();
  const overview = readAllProjects();
  const others = () => othersOf(overview.data() ?? [], props.project);
  const [picked, setPicked] = createSignal<readonly string[]>([]);
  const [copied, setCopied] = createSignal<CampaignCopies | null>(null);
  const toggle = (id: string, on: boolean) => {
    setCopied(null);
    setPicked((now) => (on ? [...now, id] : now.filter((other) => other !== id)));
  };
  const copy = mutation({
    run: (projectIds: readonly string[]) => copySubmissionCampaign({ path: { id: props.project }, body: { projectIds: [...projectIds] } }),
    onDone: (found) => {
      setCopied(found);
      setPicked([]);
      for (const one of found.copies) cache.invalidate(keyOf(one.projectId, 'campaign'));
      cache.invalidate(allProjectsKey);
    },
  });
  const tooMany = () => picked().length > mostCopies;
  return (
    <Show when={others().length > 0}>
      <form
        class={styles.copy}
        aria-labelledby="campaign-copy-title"
        onSubmit={(event) => {
          event.preventDefault();
          copy.start(picked());
        }}
      >
        <h3 id="campaign-copy-title">{text('copyCampaign')}</h3>
        <p class={submissions.muted}>{text('copyCampaignIntro')}</p>
        <fieldset class={styles.picks}>
          <For each={others()}>
            {(line) => (
              <label>
                <input
                  type="checkbox"
                  name="projects"
                  value={line.projectId}
                  checked={picked().includes(line.projectId)}
                  onChange={(event) => toggle(line.projectId, event.currentTarget.checked)}
                />
                <span>
                  {line.name}{' '}
                  <span class={styles.about}>
                    {line.domain}
                    <Show when={line.campaign}>{`${dot}${text('replacesCampaign')}`}</Show>
                  </span>
                </span>
              </label>
            )}
          </For>
        </fieldset>
        <Show when={tooMany()}>
          <p class="notice">{text('copyTooMany', { most: mostCopies })}</p>
        </Show>
        <ErrorMessage error={copy.error()} />
        <div class={`actions ${submissions.actions}`}>
          <button type="submit" disabled={copy.working() || picked().length === 0 || tooMany()}>
            {copy.working() ? text('copyingCampaign') : copyButton(picked().length)}
          </button>
        </div>
        <Show when={copied()}>
          {(found) => (
            <p class="notice" role="status">
              {copiedNote(found(), overview.data() ?? [])}
            </p>
          )}
        </Show>
      </form>
    </Show>
  );
}
