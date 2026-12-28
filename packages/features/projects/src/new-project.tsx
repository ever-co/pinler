// SPDX-License-Identifier: Apache-2.0
import { sharedKeys } from '@ever-pinler/contract-feature';
import { ErrorMessage, Icon } from '@ever-pinler/kit-ui';
import { createProject, type NewProject as NewProjectFields, type Project } from '@ever-pinler/runtime-api-client';
import { mutation, useCache } from '@ever-pinler/runtime-data';
import { keepRequest, pendingRequest, siteInRequest } from '@ever-pinler/runtime-start-request';
import { useNavigate } from '@solidjs/router';
import { Show } from 'solid-js';
import styles from './new-project.module.css';
import { text } from './texts/texts.ts';

const longestName = 120;
const projectsKey = [sharedKeys.projects];

/** What the person asked for on the start page, unless a project took it already. */
function openRequest(): string | undefined {
  const pending = pendingRequest();
  if (!pending || pending.projectId) return undefined;
  return pending.text;
}

function readFields(form: HTMLFormElement): NewProjectFields {
  const fields = new FormData(form);
  const read = (name: string) => String(fields.get(name) ?? '');
  return { name: read('name'), domain: read('domain'), market: read('market'), language: read('language') };
}

export default function NewProject() {
  const navigate = useNavigate();
  const cache = useCache();
  const request = openRequest();
  const site = siteInRequest(request ?? '') ?? '';

  function openProject(project: Project) {
    cache.write<Project[]>(projectsKey, (previous) => [
      project,
      ...(previous ?? []).filter((other) => other.id !== project.id),
    ]);
    cache.invalidate(projectsKey);
    const base = `/projects/${encodeURIComponent(project.id)}`;
    if (!request) {
      navigate(`${base}/overview`);
      return;
    }
    keepRequest({ text: request, projectId: project.id });
    navigate(`${base}/si`);
  }
  const create = mutation({ run: createProject, onDone: openProject });
  return (
    <section class={`panel form-panel ${styles.form}`}>
      <h2>{text('details')}</h2>
      <Show when={request} fallback={<p class={styles.purpose}>{text('purpose')}</p>}>
        {(asked) => (
          <div class="notice">
            <p>{text('request', { request: asked() })}</p>
            <p>{site ? text('siteKnown') : text('siteUnknown')}</p>
          </div>
        )}
      </Show>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          create.start(readFields(event.currentTarget));
        }}
      >
        <label>
          {text('name')}
          <input
            name="name"
            placeholder={text('nameExample')}
            required
            autocomplete="off"
            maxlength={longestName}
            defaultValue={site}
          />
        </label>
        <label>
          {text('domain')}
          <input
            name="domain"
            required
            placeholder={text('domainExample')}
            autocapitalize="none"
            autocorrect="off"
            defaultValue={site}
          />
        </label>
        <fieldset class={styles.audience}>
          <legend>{text('audience')}</legend>
          <div class="form-row">
            <div>
              <label>
                {text('market')}
                <input name="market" defaultValue="US" aria-describedby="project-market" required />
              </label>
              <small id="project-market">{text('marketHint')}</small>
            </div>
            <div>
              <label>
                {text('language')}
                <input name="language" defaultValue="en" aria-describedby="project-language" required />
              </label>
              <small id="project-language">{text('languageHint')}</small>
            </div>
          </div>
        </fieldset>
        <ErrorMessage error={create.error()} />
        <button type="submit" class="primary" disabled={create.working()}>
          {create.working() ? text('creating') : text('create')}
          <Icon name="arrow-right" />
        </button>
      </form>
    </section>
  );
}
