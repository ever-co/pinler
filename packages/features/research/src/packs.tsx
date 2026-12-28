// SPDX-License-Identifier: Apache-2.0
import { type SectionProps, sharedKeys } from '@ever-pinler/contract-feature';
import { ForEditors } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Field, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import {
  applyResearchPack,
  listResearchPacks,
  type PackCheck,
  type PackPreview,
  previewResearchPack,
} from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import { packKey, packsKey } from './keys.ts';
import { operationName } from './names.ts';
import styles from './packs.module.css';
import { text } from './texts/texts.ts';

const joined = (parts: readonly (string | undefined)[]) => parts.filter(Boolean).join(' · ');

/** One check as the project would save it: who measures it, with which input, and whether it is there already. */
function Check(props: { check: PackCheck }) {
  const check = () => props.check;
  const readiness = () => text(check().ready ? 'packReady' : 'packNeedsSetup');
  const inputs = () => Object.entries(check().input).map(([name, value]) => ({ label: check().fieldLabels[name] ?? name, value: String(value) }));
  const kept = () => {
    if (check().state === 'new') return undefined;
    return text(check().state === 'different' ? 'packCheckDiffers' : 'packCheckSaved');
  };
  return (
    <li>
      <h3>{check().name}</h3>
      <p>{joined([check().providerName, operationName(check().capability), readiness(), kept()])}</p>
      <dl>
        <For each={inputs()}>
          {(input) => (
            <div>
              <dt>{input.label}</dt>
              <dd>{input.value}</dd>
            </div>
          )}
        </For>
      </dl>
    </li>
  );
}

/** What a pack would put on the watchlist of the project, and the button that puts it there. */
function Preview(props: { pack: PackPreview; project: SectionProps['project'] }) {
  const cache = useCache();
  const pack = () => props.pack;
  const missing = () => pack().checks.filter((check) => check.state === 'new').length;
  const save = mutation({
    run: () => applyResearchPack({ path: { id: props.project.id, packId: pack().id }, body: { revision: pack().revision } }),
    onDone: async () => {
      await cache.invalidate(packKey(props.project.id, pack().id));
      await cache.invalidate([sharedKeys.watchlist, props.project.id]);
    },
    onFailed: () => cache.invalidate(packKey(props.project.id, pack().id)),
  });
  const added = () => save.answer()?.created;
  const category = () => text(pack().category === 'industry' ? 'industryPack' : 'localePack');
  const buttonText = () => {
    if (save.working()) return text('saving');
    return missing() > 0 ? text('addPackChecks', { count: missing() }) : text('allChecksSaved');
  };
  return (
    <>
      <p>{pack().description}</p>
      <p class={styles.facts}>{joined([category(), pack().market, pack().language, text('packRevision', { revision: pack().revision })])}</p>
      <ul class={styles.checks}>
        <For each={pack().checks}>{(check) => <Check check={check} />}</For>
      </ul>
      <Show
        when={pack().compatible}
        fallback={
          <p>
            {text('packLocale', {
              needed: joined([pack().market, pack().language]),
              market: props.project.market,
              language: props.project.language,
            })}
          </p>
        }
      >
        <ForEditors>
          <div class={styles.save}>
            <button type="button" disabled={missing() === 0 || save.working()} onClick={() => save.start()}>
              {buttonText()}
            </button>
            <p class={styles.facts}>{text('packIsFree')}</p>
          </div>
        </ForEditors>
      </Show>
      <ErrorMessage error={save.error()} />
      <Show when={added() !== undefined}>
        <p role="status">{text('packChecksAdded', { count: added() ?? 0 })}</p>
      </Show>
    </>
  );
}

/** One pack for the project, read again after its checks were saved. */
function ChosenPack(props: { id: string; project: SectionProps['project'] }) {
  const preview = query(() => ({
    key: packKey(props.project.id, props.id),
    read: (signal) => previewResearchPack({ path: { id: props.project.id, packId: props.id }, signal }),
  }));
  return (
    <>
      <ErrorMessage error={preview.error()} />
      <Show when={preview.loading()}>
        <LoadingRows label={text('loadingPacks')} rows={3} />
      </Show>
      <Show when={preview.data()}>{(pack) => <Preview pack={pack()} project={props.project} />}</Show>
    </>
  );
}

/** The packs of the installation: sets of checks made for an industry or a language. They are read when a person opens the part. */
export function ResearchPacks(props: { project: SectionProps['project'] }) {
  const project = () => props.project.id;
  const [isOpen, setIsOpen] = createSignal(false);
  const [picked, setPicked] = createSignal<string>();
  const packs = query(() => ({
    key: packsKey(project()),
    read: (signal) => listResearchPacks({ path: { id: project() }, signal }),
    when: isOpen(),
  }));
  const chosen = () => picked() ?? packs.data()?.find((pack) => pack.compatible)?.id ?? packs.data()?.[0]?.id;
  const choices = () => (packs.data() ?? []).map((pack) => ({ value: pack.id, label: pack.name }));
  return (
    <details class={`panel ${styles.packs}`} onToggle={(event) => setIsOpen(event.currentTarget.open)}>
      <summary>
        <h2>{text('packs')}</h2>
      </summary>
      <div class={styles.detail}>
        <ErrorMessage error={packs.error()} />
        <Show when={packs.loading()}>
          <LoadingRows label={text('loadingPacks')} rows={3} />
        </Show>
        <Show when={packs.succeeded() && choices().length === 0}>
          <p>{text('noPacks')}</p>
        </Show>
        <Show when={choices().length > 0}>
          <Field label={text('choosePack')}>
            {(control) => <NativeSelect id={control.id} value={chosen() ?? ''} choices={choices()} onPick={setPicked} />}
          </Field>
        </Show>
        <Show when={isOpen() && chosen()} keyed>
          {(id) => <ChosenPack id={id} project={props.project} />}
        </Show>
      </div>
    </details>
  );
}
