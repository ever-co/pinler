// SPDX-License-Identifier: Apache-2.0
// Which prospects a project leaves out: by the reason they were found, by their language, and by their site.
import { ErrorMessage, Field, LoadingRows } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { getOutreachTargeting, type OutreachTargeting, saveOutreachTargeting } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show, untrack } from 'solid-js';
import { BlockedSites } from './blocked-sites.tsx';
import { keys } from './keys.ts';
import styles from './mentions.module.css';
import { Notice, Problem } from './parts.tsx';
import { languageList, languageProblem, reasonLabel, targetingKinds, type TargetingReason } from './prospects.ts';
import { text } from './texts/texts.ts';

const refusedAsChanged = 409;

function LeaveOut(props: { chosen: readonly TargetingReason[]; onToggle: (kind: TargetingReason, chosen: boolean) => void }) {
  return (
    <fieldset class={styles.choices}>
      <legend>{text('leaveOut')}</legend>
      <For each={targetingKinds}>
        {(kind) => (
          <label class="check">
            <input
              type="checkbox"
              checked={props.chosen.includes(kind)}
              onChange={(event) => props.onToggle(kind, event.currentTarget.checked)}
            />
            {reasonLabel(kind)}
          </label>
        )}
      </For>
    </fieldset>
  );
}

function TargetingForm(props: { project: string; saved: OutreachTargeting }) {
  const cache = useCache();
  // What the form opened with. A block of a site reads the targeting again and changes nothing a person chose here.
  const opened = untrack(() => props.saved);
  const [revision, setRevision] = createSignal(opened.revision);
  const [chosen, setChosen] = createSignal<readonly TargetingReason[]>(opened.skipReasons);
  const [typed, setTyped] = createSignal(opened.languages.join(', '));
  const [problem, setProblem] = createSignal<string>();
  const [stale, setStale] = createSignal(false);
  const save = mutation({
    run: (languages: string[]) =>
      saveOutreachTargeting({ path: { id: props.project }, body: { revision: revision(), skipReasons: [...chosen()], languages } }),
    onDone: (saved) => {
      setRevision(saved.revision);
      setStale(false);
      cache.write(keys.targeting(props.project), saved);
    },
    onFailed: async (failure) => {
      if (!(failure instanceof ApiError) || failure.status !== refusedAsChanged) return;
      // The choices stay as they are; only the revision the next save goes against is read again.
      const latest = await getOutreachTargeting({ path: { id: props.project } });
      setRevision(latest.revision);
      setStale(true);
    },
  });
  function toggle(kind: TargetingReason, isChosen: boolean) {
    const others = chosen().filter((one) => one !== kind);
    setChosen(isChosen ? [...others, kind] : others);
  }
  function submit(event: SubmitEvent) {
    event.preventDefault();
    const languages = languageList(typed());
    const found = languageProblem(languages);
    setProblem(found);
    if (!found) save.start(languages);
  }
  return (
    <form class={styles.form} onSubmit={submit}>
      <LeaveOut chosen={chosen()} onToggle={toggle} />
      <Field label={text('languages')} help={text('targetingNote')}>
        {(control) => (
          <input
            id={control.id}
            value={typed()}
            placeholder={text('languagesExample')}
            aria-describedby={control.describedBy}
            onInput={(event) => setTyped(event.currentTarget.value)}
          />
        )}
      </Field>
      <Problem words={problem()} />
      <Notice words={stale() ? text('targetingChanged') : undefined} />
      <Notice words={save.succeeded() && !stale() ? text('targetingSaved') : undefined} />
      <ErrorMessage error={stale() ? undefined : save.error()} />
      <div class={styles.actions}>
        <button type="submit" disabled={save.working()}>
          {save.working() ? text('saving') : text('saveTargeting')}
        </button>
      </div>
    </form>
  );
}

export function Targeting(props: { project: string }) {
  const targeting = query(() => ({
    key: keys.targeting(props.project),
    read: (signal) => getOutreachTargeting({ path: { id: props.project }, signal }),
  }));
  return (
    <div class={styles.narrow}>
      <ErrorMessage error={targeting.error()} />
      <Show when={targeting.loading()}>
        <LoadingRows label={text('loadingTargeting')} rows={3} />
      </Show>
      <Show when={targeting.data()}>
        {(saved) => (
          <>
            <TargetingForm project={props.project} saved={saved()} />
            <BlockedSites project={props.project} sites={saved().blockedDomains} />
          </>
        )}
      </Show>
    </div>
  );
}
