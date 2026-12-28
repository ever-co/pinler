// SPDX-License-Identifier: Apache-2.0
// Whether the people of a workspace run the site of their project, and what they put on the site to prove it.
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { CopyButton, ErrorMessage, LoadingRows, Status } from '@ever-pinler/kit-ui';
import { checkProjectOwnership, getProjectOwnership, type ProjectOwnership } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { For, Show } from 'solid-js';
import { notLooked, ownershipSummary } from './ownership.ts';
import styles from './site-ownership.module.css';
import { text } from './texts/texts.ts';

const keyOf = (project: string) => ['projects', 'ownership', project];

function Proofs(props: { ownership: ProjectOwnership }) {
  const record = () => props.ownership.record;
  return (
    <dl class={styles.proofs}>
      <div>
        <dt>{text('dnsRecord')}</dt>
        <dd>
          <span>
            {text('recordOn')} <code>{record().host}</code> {text('recordValue')} <code>{record().value}</code>
          </span>
          <CopyButton label={text('copyValue')} text={record().value} />
        </dd>
      </div>
      <div>
        <dt>{text('orTag')}</dt>
        <dd>
          <span>
            {text('tagPut')} <code>{props.ownership.metaTag}</code> {text('tagPlace', { domain: props.ownership.domain })}
          </span>
          <CopyButton label={text('copyTag')} text={props.ownership.metaTag} />
        </dd>
      </div>
    </dl>
  );
}

export default function SiteOwnership(props: SectionProps) {
  const cache = useCache();
  const id = () => props.project.id;
  const ownership = query(() => ({
    key: keyOf(id()),
    read: (signal) => getProjectOwnership({ path: { id: id() }, signal }),
  }));
  const check = mutation<string, ProjectOwnership>({
    run: (project) => checkProjectOwnership({ path: { id: project } }),
    onDone: (found, project) => cache.write(keyOf(project), found),
  });
  // A check that still runs for the project that was open before says nothing about this one.
  const isOfThis = () => check.input() === id();
  const isChecking = () => isOfThis() && check.working();
  const error = () => ownership.error() || (isOfThis() && check.error());
  return (
    <section class="panel" aria-labelledby="site-ownership">
      <div class="panel-title">
        <h2 id="site-ownership">{text('siteOwnership')}</h2>
        <Show when={ownership.data()}>
          {(found) => (
            <Status
              status={found().verified ? 'completed' : 'queued'}
              label={text(found().verified ? 'isProven' : 'notProven')}
            />
          )}
        </Show>
      </div>
      <ErrorMessage error={error()} />
      <Show when={ownership.loading()}>
        <LoadingRows label={text('loadingOwnership')} rows={2} />
      </Show>
      <Show when={ownership.data()}>
        {(found) => (
          <div class={styles.body}>
            <div class={styles.said} aria-live="polite">
              <p>{ownershipSummary(found())}</p>
              <Show when={notLooked(found())}>{(why) => <p>{why()}</p>}</Show>
            </div>
            <Show when={!found().verified}>
              <Proofs ownership={found()} />
            </Show>
            <Show when={found().problems.length > 0}>
              <ul class={styles.missed}>
                <For each={found().problems}>{(problem) => <li>{problem}</li>}</For>
              </ul>
            </Show>
            <div class={styles.controls}>
              <ForEditors>
                <button
                  type="button"
                  class={found().verified ? 'text-button' : 'primary'}
                  disabled={isChecking()}
                  onClick={() => check.start(id())}
                >
                  {text(isChecking() ? 'checking' : 'checkNow')}
                </button>
              </ForEditors>
              <Show when={found().verified}>
                <span>
                  {text('keepProof')} {text('checkedWeekly')}
                </span>
              </Show>
            </div>
          </div>
        )}
      </Show>
    </section>
  );
}
