// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { ErrorMessage, Field, Link, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { type BrandView, saveVisibilityBrand } from '@ever-pinler/runtime-api-client/api';
import { mutation, useCache } from '@ever-pinler/runtime-data';
import { createSignal, Show } from 'solid-js';
import { createBrand, createModels } from './brand-state.ts';
import { companyWritten, DomainFields, NameFields, otherProblem, problemOf } from './company-fields.tsx';
import { Competitors } from './competitors.tsx';
import { Notices } from './notices.tsx';
import { Markets } from './markets.tsx';
import { Personas } from './personas.tsx';
import { Research } from './research.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const ways = ['model', 'names'] as const;

/** The save was written over a brand somebody else, or a mark on another page, has changed since. */
const isOutdated = (error: unknown) => error instanceof ApiError && error.code === 'brand_changed';

/** The host of a website as the server keeps it, without the path the brand is. */
const hostOf = (website: string) => website.split('/')[0];

/** The model that reads the answers and labels the prompts. It is chosen here and nowhere else. */
function JudgeModel(props: { project: string; brand: BrandView | null; mode: string; picked: string; onPick: (plugin: string) => void }) {
  const models = createModels(() => props.project);
  const choices = () => {
    const kept = props.brand?.judgePlugin;
    const known = models.data() ?? [];
    const offered = known.filter((one) => one.ready || one.plugin === kept).map((one) => ({ value: one.plugin, label: one.ready ? one.title : text('modelNotReady', { model: one.title }) }));
    // The plugin of the kept model may be gone from this server.
    const gone = kept && models.data() && !known.some((one) => one.plugin === kept) ? [{ value: kept, label: text('modelNotReady', { model: kept }) }] : [];
    return [...(kept ? [] : [{ value: '', label: text('noJudgeModel') }]), ...offered, ...gone];
  };
  const exactOf = (plugin: string) => (plugin === (props.brand?.judgePlugin ?? '') ? (props.brand?.judgeModel ?? '') : '');
  return (
    <Show when={models.data()} fallback={<Show when={models.error()} fallback={<LoadingRows label={text('researchLoading')} rows={1} />}><ErrorMessage error={models.error()} /></Show>}>
      <Field label={text('judgeModel')} help={text(props.mode === 'names' ? 'judgeModelForPrompts' : 'judgeModelHelp')}>
        {(control) => <NativeSelect id={control.id} describedBy={control.describedBy} value={props.picked} choices={choices()} onPick={props.onPick} />}
      </Field>
      <Show when={props.picked} keyed>
        {(plugin) => (
          <Field label={text('modelName')} help={text('modelNameHelp')}>
            {(control) => <input id={control.id} name="judgeModel" type="text" maxlength="200" autocomplete="off" spellcheck={false} defaultValue={exactOf(plugin)} aria-describedby={control.describedBy} />}
          </Field>
        )}
      </Show>
    </Show>
  );
}

function BrandForm(props: { project: SectionProps['project']; brand: BrandView | null }) {
  const cache = useCache();
  const [way, setWay] = createSignal<string>();
  const [plugin, setPlugin] = createSignal<string>();
  const [isSaved, setIsSaved] = createSignal(false);
  const judgeMode = () => way() ?? props.brand?.judgeMode ?? 'model';
  const judgePlugin = () => plugin() ?? props.brand?.judgePlugin ?? '';
  const save = mutation({
    run: (form: HTMLFormElement) => {
      const written = new FormData(form);
      const exact = written.get('judgeModel');
      // The fields of the model may not be there yet; then the one that stands is kept.
      const judge = exact === null ? {} : { judgePlugin: judgePlugin(), judgeModel: String(exact).trim() || null };
      const body = { ...companyWritten(written), website: String(written.get('website') ?? '').trim(), judgeMode: judgeMode(), ...judge, revision: props.brand?.revision ?? 0 };
      return saveVisibilityBrand({ path: { id: props.project.id }, body });
    },
    onStart: () => setIsSaved(false),
    onDone: () => {
      setIsSaved(true);
      // The names of the brand decide every figure and which prompts are branded.
      void cache.invalidate(['visibility']);
    },
    onFailed: async (error) => {
      if (isOutdated(error)) await cache.invalidate(['visibility', 'brand', props.project.id]);
    },
  });
  return (
    <form
      class={styles.brandForm}
      onSubmit={(event) => {
        event.preventDefault();
        save.start(event.currentTarget);
      }}
    >
      <NameFields company={props.brand?.company} error={save.error()} />
      <Field label={text('brandWebsite')} help={text('brandWebsiteHelp')} problem={problemOf(save.error(), 'website')}>
        {(control) => <input id={control.id} name="website" type="text" inputmode="url" required autocomplete="off" spellcheck={false} defaultValue={props.brand?.website ?? props.project.domain} aria-describedby={control.describedBy} aria-invalid={control.invalid} />}
      </Field>
      <DomainFields company={props.brand?.company} site={hostOf(props.brand?.website ?? '')} error={save.error()} />
      <Field label={text('judgeWay')} help={text(judgeMode() === 'names' ? 'judgeByNamesHelp' : 'judgeByModelHelp')}>
        {(control) => <NativeSelect id={control.id} describedBy={control.describedBy} value={judgeMode()} choices={ways.map((one) => ({ value: one, label: text(`judgeBy.${one}`) }))} onPick={setWay} />}
      </Field>
      <JudgeModel project={props.project.id} brand={props.brand} mode={judgeMode()} picked={judgePlugin()} onPick={setPlugin} />
      <Show when={isOutdated(save.error())} fallback={<ErrorMessage error={otherProblem(save.error())} />}>
        <p class="notice" role="status">{text('brandChanged')}</p>
      </Show>
      <div class={styles.buttons}>
        <button type="submit" class="primary" disabled={save.working()}>
          {save.working() ? text('saving') : text(props.brand ? 'saveBrand' : 'startBrand')}
        </button>
        <Show when={isSaved()}>
          <span class={styles.muted} role="status">{text('brandSaved')}</span>
        </Show>
      </div>
    </form>
  );
}

/** The brand the answers are read for, the competitors it is compared with, who asks and where from. */
export default function BrandPage(props: SectionProps) {
  const id = () => props.project.id;
  const brand = createBrand(id);
  return (
    <div class={styles.page}>
      <Notices project={id()} base={props.base} />
      <p>
        <Link class="text-link" href={`${props.base}/visibility/settings`}>
          {text('backToSettings')}
        </Link>
      </p>
      <ErrorMessage error={brand.error()} />
      <Show when={brand.data()} fallback={<Show when={!brand.error()}><LoadingRows label={text('brandLoading')} rows={4} /></Show>}>
        {(found) => (
          <>
            <section class="panel" aria-labelledby="visibility-brand">
              <h2 id="visibility-brand" class={styles.heading}>{text('yourBrandTitle')}</h2>
              <p class={styles.hint}>{text(found().brand ? 'yourBrandNote' : 'firstBrandNote')}</p>
              <BrandForm project={props.project} brand={found().brand} />
            </section>
            <Research project={props.project} brand={found().brand} />
            <Show when={found().brand}>{(saved) => <Competitors project={id()} brand={saved().company} />}</Show>
            <Personas project={id()} />
            <Markets project={id()} />
          </>
        )}
      </Show>
    </div>
  );
}
