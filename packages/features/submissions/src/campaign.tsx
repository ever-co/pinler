// SPDX-License-Identifier: Apache-2.0
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Link, LoadingRows } from '@ever-pinler/kit-ui';
import {
  approveCampaignTargets,
  type CampaignTarget,
  decideCampaignTarget,
  getSubmissionCampaign,
  type SubmissionCampaign,
  type SubmissionCampaignInput,
  saveSubmissionCampaign,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show, untrack } from 'solid-js';
import { type Prepare, prepareEntry } from './destinations.tsx';
import { CampaignCopy } from './all-projects.tsx';
import { CampaignAuthority } from './authority.tsx';
import { campaignPaces, dueNote, goalOf, monogramOf, nextStep, paceOf, paceSummary, rankingGoals, targetStatus } from './labels.ts';
import { entryAddress, keyOf } from './parts.tsx';
import { allProjectsKey } from './projects.ts';
import styles from './submissions.module.css';
import { text } from './texts/texts.ts';

type Settings = Required<SubmissionCampaignInput>;
type Running = { view: SubmissionCampaign; settings: Settings; pace: NonNullable<SubmissionCampaign['pace']> };

const shownAtFirst = 8;

function runningCampaign(view: SubmissionCampaign | undefined): Running | null {
  if (!view?.campaign || !view.pace) return null;
  const { goal, size, paceCount, pacePer, paused } = view.campaign;
  return { view, settings: { goal, size, paceCount, pacePer, paused }, pace: view.pace };
}

function approvable(target: CampaignTarget) {
  return target.state !== 'approved' && target.destination !== null;
}

/** The step a due target needs: its entry when it has one past preparing, else preparing it. */
function DueAction(props: { target: CampaignTarget; base: string; prepare: Prepare }) {
  const preparing = () => props.prepare.working() && props.prepare.input() === props.target.destinationId;
  const opens = () => (props.target.next !== 'prepare' ? props.target.submission : null);
  return (
    <Show
      when={opens()}
      fallback={
        <ForEditors>
          <button
            type="button"
            class="text-button"
            disabled={props.prepare.working()}
            onClick={() => props.prepare.start(props.target.destinationId)}
          >
            {preparing() ? text('preparing') : text('prepareEntry')}
          </button>
        </ForEditors>
      }
    >
      {(entry) => (
        <Link class="text-link" href={entryAddress(props.base, entry().id)}>
          {text('openDue')}
        </Link>
      )}
    </Show>
  );
}

function CampaignForm(props: { settings: Settings | null; working: boolean; onSave: (body: Settings) => void; onCancel: () => void }) {
  // The fields start from the saved campaign and then belong to the person: nothing read later writes over them.
  const saved = untrack(() => props.settings);
  const saveLabel = () => {
    if (props.working) return text('saving');
    return props.settings ? text('saveCampaign') : text('proposeTargets');
  };
  const submit = (event: SubmitEvent & { currentTarget: HTMLFormElement }) => {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const value = (name: string) => String(form.get(name) ?? '');
    props.onSave({
      goal: goalOf(value('goal')),
      size: Number(value('size')),
      paceCount: Number(value('paceCount')),
      pacePer: paceOf(value('pacePer')),
      paused: props.settings?.paused ?? false,
    });
  };
  return (
    <form class={styles.form} onSubmit={submit}>
      <div class="form-row">
        <label>
          {text('rankBy')}
          <select name="goal" value={saved?.goal ?? 'fit'}>
            <For each={rankingGoals}>{(value) => <option value={value}>{text(`goal.${value}`)}</option>}</For>
          </select>
        </label>
        <label>
          {text('aimAt')}
          <input name="size" type="number" required min={1} max={200} value={saved?.size ?? 25} />
        </label>
      </div>
      <div class="form-row">
        <label>
          {text('entriesAtMost')}
          <input name="paceCount" type="number" required min={1} max={100} value={saved?.paceCount ?? 3} />
        </label>
        <label>
          {text('every')}
          <select name="pacePer" value={saved?.pacePer ?? 'day'}>
            <For each={campaignPaces}>{(value) => <option value={value}>{text(`pace.${value}`)}</option>}</For>
          </select>
        </label>
      </div>
      <p class={styles.muted}>{text('savingProposes')}</p>
      <div class={`actions ${styles.actions}`}>
        <button class="primary" disabled={props.working}>
          {saveLabel()}
        </button>
        <button type="button" class="text-button" onClick={() => props.onCancel()}>
          {text('cancel')}
        </button>
      </div>
    </form>
  );
}

function TargetRow(props: { target: CampaignTarget; busy: boolean; decide: (decision: 'approve' | 'drop') => void }) {
  return (
    <li class={styles.item}>
      <span class={styles.mark} aria-hidden="true">
        {monogramOf(props.target.destination?.name ?? props.target.destinationId)}
      </span>
      <div class={styles.itemBody}>
        <h4>{props.target.destination?.name ?? props.target.destinationId}</h4>
        <p class={styles.muted}>{targetStatus(props.target)}</p>
      </div>
      <ForEditors>
        <div class={styles.itemControls}>
          <Show when={approvable(props.target)}>
            <button type="button" class="text-button" disabled={props.busy} onClick={() => props.decide('approve')}>
              {text('approveTarget')}
            </button>
          </Show>
          <Show when={props.target.state !== 'dropped'}>
            <button type="button" class="text-button" disabled={props.busy} onClick={() => props.decide('drop')}>
              {text('dropTarget')}
            </button>
          </Show>
        </div>
      </ForEditors>
    </li>
  );
}

function Plan(props: { running: Running; base: string; prepare: Prepare; busy: boolean; decide: (target: string, decision: 'approve' | 'drop') => void; approveAll: () => void }) {
  const [showAll, setShowAll] = createSignal(false);
  const all = () => props.running.view.targets;
  const proposed = () => all().filter((target) => target.state === 'proposed').length;
  const shown = () => (showAll() ? all() : all().slice(0, shownAtFirst));
  const note = () => dueNote(props.running.view);
  return (
    <>
      <div class={styles.listHead}>
        <h3>{text('dueNow')}</h3>
      </div>
      <Show when={note()}>{(found) => <p class={styles.muted}>{found()}</p>}</Show>
      <ul class={styles.items}>
        <For each={props.running.view.due}>
          {(target) => (
            <li class={styles.item}>
              <span class={styles.mark} aria-hidden="true">
                {monogramOf(target.destination?.name ?? target.destinationId)}
              </span>
              <div class={styles.itemBody}>
                <h4>{target.destination?.name}</h4>
                <Show when={target.next}>{(step) => <p class={styles.muted}>{nextStep(step())}</p>}</Show>
              </div>
              <div class={styles.itemControls}>
                <DueAction target={target} base={props.base} prepare={props.prepare} />
              </div>
            </li>
          )}
        </For>
      </ul>
      <div class={styles.listHead}>
        <h3>{text('campaignTargets')}</h3>
        <Show when={proposed() > 0}>
          <ForEditors>
            <button type="button" disabled={props.busy} onClick={() => props.approveAll()}>
              {text('approveProposed', { count: proposed() })}
            </button>
          </ForEditors>
        </Show>
      </div>
      <Show when={all().length === 0}>
        <p class={styles.muted}>{text('noTargetLeft')}</p>
      </Show>
      <ul class={styles.items}>
        <For each={shown()}>
          {(target) => <TargetRow target={target} busy={props.busy} decide={(decision) => props.decide(target.destinationId, decision)} />}
        </For>
      </ul>
      <Show when={all().length > shownAtFirst}>
        <button type="button" class="text-button" onClick={() => setShowAll((value) => !value)}>
          {showAll() ? text('showFirst') : text('showAll', { count: all().length })}
        </button>
      </Show>
    </>
  );
}

/** The campaign of the project: which destinations to aim at, and how many entries come due each day or week. */
export function Campaign(props: { project: string; base: string }) {
  const cache = useCache();
  const [editing, setEditing] = createSignal(false);
  const key = () => keyOf(props.project, 'campaign');
  const view = query(() => ({
    key: key(),
    read: (signal) => getSubmissionCampaign({ path: { id: props.project }, signal }),
  }));
  const show = (found: SubmissionCampaign) => {
    cache.write(key(), found);
    void cache.invalidate(allProjectsKey);
  };
  const save = mutation({
    run: (body: Settings) => saveSubmissionCampaign({ path: { id: props.project }, body }),
    onDone: (found) => {
      show(found);
      setEditing(false);
    },
  });
  const decide = mutation({
    run: (body: { destinationId: string; decision: 'approve' | 'drop' }) => decideCampaignTarget({ path: { id: props.project }, body }),
    onDone: show,
  });
  const approveAll = mutation({
    run: () => approveCampaignTargets({ path: { id: props.project } }),
    onDone: show,
  });
  const prepare = prepareEntry(
    () => props.project,
    () => props.base,
  );
  const running = () => runningCampaign(view.data());
  const offerPlan = () => view.data() !== undefined && !running() && !editing();
  const busy = () => decide.working() || approveAll.working();
  const approved = () => running()?.view.targets.filter((target) => target.state === 'approved').length ?? 0;
  const error = () => view.error() ?? save.error() ?? decide.error() ?? approveAll.error() ?? prepare.error();
  return (
    <section class="panel">
      <div class="panel-title">
        <h2>{text('campaignTitle')}</h2>
        <Show when={running()}>
          {(found) => <span class="counter">{text('targetsApproved', { approved: approved(), size: found().settings.size })}</span>}
        </Show>
      </div>
      <ErrorMessage error={error()} />
      <Show when={view.loading()}>
        <LoadingRows label={text('readingCampaign')} />
      </Show>
      <Show when={offerPlan()}>
        <ForEditors first>
          <p class={styles.intro}>{text('campaignIntro')}</p>
          <div>
            <button type="button" class="primary" onClick={() => setEditing(true)}>
              {text('planCampaign')}
            </button>
          </div>
        </ForEditors>
      </Show>
      <Show when={editing()}>
        <CampaignForm settings={running()?.settings ?? null} working={save.working()} onSave={(body) => save.start(body)} onCancel={() => setEditing(false)} />
      </Show>
      <Show when={!editing() ? running() : null}>
        {(found) => (
          <>
            <div class={`${styles.row} ${styles.settings}`}>
              <p class={styles.muted}>
                {text('rankedBy', { goal: text(`goal.${found().settings.goal}`).toLowerCase(), pace: paceSummary(found().pace) })}
              </p>
              <ForEditors>
                <div class={`actions ${styles.actions}`}>
                  <button type="button" onClick={() => setEditing(true)}>
                    {text('editCampaign')}
                  </button>
                  <button
                    type="button"
                    disabled={save.working()}
                    onClick={() => save.start({ ...found().settings, paused: !found().settings.paused })}
                  >
                    {found().settings.paused ? text('resume') : text('pause')}
                  </button>
                </div>
              </ForEditors>
            </div>
            <Plan
              running={found()}
              base={props.base}
              prepare={prepare}
              busy={busy()}
              decide={(destinationId, decision) => decide.start({ destinationId, decision })}
              approveAll={() => approveAll.start(undefined)}
            />
            <CampaignAuthority project={props.project} />
            <ForEditors>
              <CampaignCopy project={props.project} />
            </ForEditors>
          </>
        )}
      </Show>
    </section>
  );
}
