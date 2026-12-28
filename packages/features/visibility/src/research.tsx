// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, Field, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import {
  addVisibilityPrompt,
  type BrandView,
  type CompanyView,
  type Draft,
  type DraftCompany,
  type DraftPersona,
  type DraftPrompt,
  type DomainView,
  getVisibilitySetup,
  listPersonas,
  listVisibilityCompanies,
  listVisibilityPrompts,
  savePersona,
  saveVisibilityBrand,
  saveVisibilityCompany,
  type SetupView,
  startVisibilitySetup,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { createModels } from './brand-state.ts';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
const names = new Intl.ListFormat('en', { type: 'conjunction' });
/** The answer a first look at the page gives while no research has run. */
const isWaiting = (run: SetupView | null | undefined) => run?.state === 'queued' || run?.state === 'running';

const keyOf = (written: string) => written.trim().toLowerCase();
/** An address with a path is an account; a bare domain is a site. */
const domainOf = (domain: string): DomainView => ({ domain, kind: domain.includes('/') ? 'social' : 'site' });
const detailOf = (parts: readonly (string | null | undefined)[]) => parts.filter(Boolean).join(' · ');

/** One thing a draft proposes, and how it is saved. */
interface Proposal {
  id: string;
  group: 'brand' | 'competitors' | 'personas' | 'prompts';
  label: string;
  detail: string;
  save: (saved: Map<string, string>) => Promise<unknown>;
}

interface Kept {
  brand: CompanyView | undefined;
  competitors: readonly CompanyView[];
  personas: readonly { id: string; name: string }[];
  prompts: readonly { text: string }[];
}

/** What the draft proposes and the project does not have yet, in the order it is saved. */
function proposalsOf(project: { id: string; domain: string }, draft: Draft, kept: Kept): Proposal[] {
  const path = { id: project.id };
  const company = (one: DraftCompany) => ({ name: one.name, otherNames: one.otherNames ?? [], description: one.description ?? null, domains: (one.domains ?? []).map(domainOf) });
  const companyDetail = (one: DraftCompany) => detailOf([one.description, ...(one.otherNames ?? []), ...(one.domains ?? [])]);
  const has = (list: readonly string[], name: string) => list.some((one) => keyOf(one) === keyOf(name));
  const brand = kept.brand ? [] : [draft.brand];
  const competitorNames = kept.competitors.flatMap((one) => [one.name, ...one.otherNames]);
  const competitors = (draft.competitors ?? []).filter((one) => !has(competitorNames, one.name));
  const personas = (draft.personas ?? []).filter((one) => !has(kept.personas.map((persona) => persona.name), one.name));
  const prompts = (draft.prompts ?? []).filter((one) => !has(kept.prompts.map((prompt) => prompt.text), one.text));
  return [
    ...brand.map((one): Proposal => ({ id: 'brand', group: 'brand', label: one.name, detail: companyDetail(one), save: () => saveVisibilityBrand({ path, body: { ...company(one), website: project.domain, revision: 0 } }) })),
    ...competitors.map((one): Proposal => ({ id: `competitor ${one.name}`, group: 'competitors', label: one.name, detail: companyDetail(one), save: () => saveVisibilityCompany({ path, body: { id: null, ...company(one) } }) })),
    ...personas.map((one: DraftPersona): Proposal => ({
      id: `persona ${one.name}`,
      group: 'personas',
      label: one.name,
      detail: detailOf([one.role, one.need, one.budget, one.place]),
      save: async (saved) => {
        const persona = await savePersona({ path, body: { id: null, name: one.name, role: one.role ?? null, need: one.need ?? null, budget: one.budget ?? null, place: one.place ?? null } });
        saved.set(keyOf(persona.name), persona.id);
      },
    })),
    ...prompts.map((one: DraftPrompt): Proposal => ({
      id: `prompt ${one.text}`,
      group: 'prompts',
      label: one.text,
      detail: detailOf([one.persona, ...(one.tags ?? [])]),
      save: (saved) => addVisibilityPrompt({ path, body: { text: one.text, tags: one.tags ?? [], personaId: saved.get(keyOf(one.persona ?? '')) ?? null, suggested: true } }),
    })),
  ];
}

/** What the server did not take of a draft, and its sentence on why. */
interface LeftOut {
  why: string;
  labels: string[];
}

/** The server said no to this one item. The others may still be saved. */
const isRefusal = (error: unknown): error is ApiError => error instanceof ApiError && (error.status === 409 || error.status === 422);

/** The items that were refused, each sentence once: past the limit of prompts it is the same for all of them. */
function Refused(props: { of: readonly LeftOut[] }) {
  return (
    <Show when={props.of.length > 0}>
      <div class="notice error" role="alert">
        <For each={props.of}>
          {(one) => (
            <div>
              {text('draftRefused', { items: names.format(one.labels.map((label) => text('quoted', { label }))) })} {one.why}
            </div>
          )}
        </For>
      </div>
    </Show>
  );
}

const groups = ['brand', 'competitors', 'personas', 'prompts'] as const;

/** The draft, read and ticked before any of it is saved. */
function DraftReview(props: { project: { id: string; domain: string }; draft: Draft; brand?: CompanyView }) {
  const cache = useCache();
  const id = () => props.project.id;
  const competitors = query(() => ({ key: ['visibility', 'companies', id()], read: (signal) => listVisibilityCompanies({ path: { id: id() }, signal }) }));
  const personas = query(() => ({ key: ['visibility', 'personas', id()], read: (signal) => listPersonas({ path: { id: id() }, signal }) }));
  const prompts = query(() => ({ key: ['visibility', 'prompts', id()], read: (signal) => listVisibilityPrompts({ path: { id: id() }, signal }) }));
  const [left, setLeft] = createSignal<ReadonlySet<string>>(new Set());
  const [saved, setSaved] = createSignal(0);
  const kept = (): Kept | undefined => {
    const [rivals, buyers, asked] = [competitors.data(), personas.data(), prompts.data()];
    return rivals && buyers && asked ? { brand: props.brand, competitors: rivals, personas: buyers.personas, prompts: asked.prompts } : undefined;
  };
  const proposals = () => {
    const now = kept();
    return now ? proposalsOf(props.project, props.draft, now) : [];
  };
  const ticked = () => proposals().filter((one) => !left().has(one.id));
  const save = mutation({
    run: async (chosen: readonly Proposal[]) => {
      setSaved(0);
      const ids = new Map((personas.data()?.personas ?? []).map((one) => [keyOf(one.name), one.id]));
      const refused = new Map<string, string[]>();
      for (const one of chosen) {
        try {
          await one.save(ids);
          setSaved((count) => count + 1);
        } catch (error) {
          if (!isRefusal(error)) throw error;
          refused.set(error.message, [...(refused.get(error.message) ?? []), one.label]);
          // Nothing else can be saved without the brand.
          if (one.group === 'brand') break;
        }
      }
      return [...refused].map(([why, labels]): LeftOut => ({ why, labels }));
    },
    onSettled: () => cache.invalidate(['visibility']),
  });
  const tick = (proposal: string, on: boolean) => {
    const next = new Set(left());
    if (on) next.delete(proposal);
    else next.add(proposal);
    setLeft(next);
  };
  // Competitors, personas and prompts stand on the brand, so it is saved first or was there before.
  const needsBrand = () => !props.brand && left().has('brand');
  return (
    <Show when={kept()} fallback={<LoadingRows label={text('draftLoading')} rows={3} />}>
      <Show when={proposals().length > 0} fallback={<p class={styles.muted}>{text('draftSaved')}</p>}>
        <form
          class={styles.form}
          aria-label={text('draftTitle')}
          onSubmit={(event) => {
            event.preventDefault();
            save.start(ticked());
          }}
        >
          <p>{text('draftNote')}</p>
          <For each={groups}>
            {(group) => (
              <Show when={proposals().some((one) => one.group === group)}>
                <fieldset class={styles.draftGroup} disabled={save.working()}>
                  <legend>{text(`draft.${group}`)}</legend>
                  <For each={proposals().filter((one) => one.group === group)}>
                    {(one) => (
                      <div>
                        <label class="check">
                          <input type="checkbox" checked={!left().has(one.id)} onChange={(event) => tick(one.id, event.currentTarget.checked)} />
                          {one.label}
                        </label>
                        <Show when={one.detail}>
                          <span class={styles.draftDetail}>{one.detail}</span>
                        </Show>
                      </div>
                    )}
                  </For>
                </fieldset>
              </Show>
            )}
          </For>
          <Refused of={save.answer() ?? []} />
          <ErrorMessage error={save.error()} />
          <div class={styles.buttons}>
            <button type="submit" class={props.brand ? 'quiet' : 'primary'} disabled={save.working() || ticked().length === 0 || needsBrand()}>
              {save.working() ? text('draftSaving', { saved: numbers.format(saved()), all: numbers.format(ticked().length) }) : text('saveDraft', { count: ticked().length, number: numbers.format(ticked().length) })}
            </button>
            <Show when={needsBrand()}>
              <span class={styles.muted}>{text('draftNeedsBrand')}</span>
            </Show>
          </div>
        </form>
      </Show>
    </Show>
  );
}

/** A writing model drafts the brand, its competitors, its buyers and first prompts. The person picks the model first,
 * and nothing is saved before the person says so. */
export function Research(props: { project: { id: string; domain: string }; brand: BrandView | null }) {
  const cache = useCache();
  const id = () => props.project.id;
  const [picked, setPicked] = createSignal('');
  const models = createModels(id);
  const latest = query(() => ({
    key: ['visibility', 'setup', id()],
    read: async (signal): Promise<{ run: SetupView | null }> => {
      try {
        return { run: await getVisibilitySetup({ path: { id: id() }, signal }) };
      } catch (error) {
        if (error instanceof ApiError && error.code === 'setup_not_started') return { run: null };
        throw error;
      }
    },
    poll: (data) => (isWaiting(data?.run) ? 2000 : false),
  }));
  const run = () => latest.data()?.run;
  const ready = () => (models.data() ?? []).filter((model) => model.ready);
  const model = () => picked() || ready().find((one) => one.plugin === run()?.model)?.plugin || ready()[0]?.plugin || '';
  const start = mutation({
    run: (form: HTMLFormElement) => startVisibilitySetup({ path: { id: id() }, body: { model: model(), modelName: String(new FormData(form).get('modelName') ?? '').trim() || null } }),
    onSettled: () => cache.invalidate(['visibility', 'setup', id()]),
  });
  const stopped = () => (run()?.state === 'refused' || run()?.state === 'failed' ? run() : undefined);
  return (
    <section class="panel" aria-labelledby="visibility-research">
      <h2 id="visibility-research" class={styles.heading}>{text('researchTitle')}</h2>
      <p class={styles.hint}>{text('researchNote', { website: props.brand?.website ?? props.project.domain })}</p>
      <ErrorMessage error={models.error() ?? latest.error()} />
      <Show when={models.data() && latest.data()} fallback={<Show when={!models.error() && !latest.error()}><LoadingRows label={text('researchLoading')} rows={2} /></Show>}>
        <Show when={ready().length > 0} fallback={<p class={styles.muted}>{text('noModelReady')}</p>}>
          <form
            class={styles.importForm}
            onSubmit={(event) => {
              event.preventDefault();
              start.start(event.currentTarget);
            }}
          >
            <Field label={text('writingModel')}>
              {(control) => <NativeSelect id={control.id} value={model()} choices={ready().map((one) => ({ value: one.plugin, label: one.title }))} onPick={setPicked} />}
            </Field>
            <Field label={text('modelName')} help={text('modelNameHelp')}>
              {(control) => <input id={control.id} name="modelName" type="text" maxlength="200" autocomplete="off" spellcheck={false} aria-describedby={control.describedBy} />}
            </Field>
            <div class="actions">
              <button type="submit" class="quiet" disabled={start.working() || isWaiting(run())}>
                {isWaiting(run()) ? text('researching') : text(run() ? 'researchAgain' : 'startResearch')}
              </button>
            </div>
            <ErrorMessage error={start.error()} />
          </form>
        </Show>
        <Show when={isWaiting(run())}>
          <p class={styles.muted} role="status">{text('researchRuns')}</p>
        </Show>
        <Show when={stopped()}>
          {(end) => (
            <div class={styles.refusal} role="status">
              <p>{text(end().state === 'refused' ? 'modelRefused' : 'researchFailed')}</p>
              <blockquote>{end().message}</blockquote>
              <p class={styles.muted}>{text('pickAnother')}</p>
            </div>
          )}
        </Show>
        <Show when={run()?.draft}>{(draft) => <DraftReview project={props.project} draft={draft()} brand={props.brand?.company} />}</Show>
      </Show>
    </section>
  );
}
