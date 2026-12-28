// SPDX-License-Identifier: Apache-2.0
import { allows } from '@ever-pinler/contract-feature';
import { useFrame } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, Field, LoadingRows, NativeSelect } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { getVisibilitySettings, previewVisibilityLeaving, type SettingsView, saveVisibilitySettings } from '@ever-pinler/runtime-api-client/api';
import { mutation, query, useCache } from '@ever-pinler/runtime-data';
import { createSignal, Show } from 'solid-js';
import { answersLeaving, dayOf } from './parts.tsx';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

const numbers = new Intl.NumberFormat('en');
/** The months proposed beside keeping everything: a month can be read next to the one a year before. */
const proposed = 13;
const most = 1200;

const monthCount = (months: number) => text('monthCount', { count: months, number: numbers.format(months) });

/** What the project keeps, in a sentence. */
const keptLine = (settings: SettingsView) => (settings.retentionMonths ? text('keptFor', { months: monthCount(settings.retentionMonths) }) : text('keepsEverything'));

/** The choice of an owner: everything, the proposal, or another number of months. A number is saved only once the
 * person could read which answers it would remove. */
function Choice(props: { project: string; settings: SettingsView }) {
  const cache = useCache();
  const saved = () => props.settings.retentionMonths ?? undefined;
  const nameOf = (months: number | undefined) => {
    if (!months) return 'everything';
    return months === proposed ? 'proposed' : 'other';
  };
  const [picked, setPicked] = createSignal(nameOf(saved()));
  const [typed, setTyped] = createSignal(saved() === proposed ? '' : String(saved() ?? ''));
  const months = () => {
    if (picked() === 'everything') return undefined;
    return picked() === 'proposed' ? proposed : Number(typed());
  };
  const isNumber = (value: number | undefined): value is number => value !== undefined && Number.isInteger(value) && value >= 1 && value <= most;
  const changed = () => {
    const chosen = months();
    return isNumber(chosen) && chosen !== saved() ? chosen : undefined;
  };
  const preview = query(() => {
    const chosen = changed();
    return {
      key: ['visibility', 'leaving', props.project, chosen],
      when: chosen !== undefined,
      read: (signal) => previewVisibilityLeaving({ path: { id: props.project }, query: { months: chosen ?? proposed }, signal }),
    };
  });
  const canSave = () => (months() === undefined ? saved() !== undefined : changed() !== undefined && preview.succeeded());
  const save = mutation({
    run: () => saveVisibilitySettings({ path: { id: props.project }, body: { retentionMonths: months() ?? null } }),
    onDone: () => cache.invalidate(['visibility']),
  });
  const wrong = () => {
    const error = save.error();
    if (picked() === 'other' && typed() !== '' && !isNumber(Number(typed()))) return text('wrongMonths');
    return error instanceof ApiError && error.code === 'invalid_retention' ? error.message : undefined;
  };
  return (
    <form
      class={styles.monthsForm}
      onSubmit={(event) => {
        event.preventDefault();
        if (canSave()) save.start();
      }}
    >
      <Field label={text('keepAnswers')} help={text('proposalWhy')}>
        {(control) => (
          <NativeSelect
            id={control.id}
            describedBy={control.describedBy}
            value={picked()}
            choices={[
              { value: 'everything', label: text('keepEverything') },
              { value: 'proposed', label: text('keepProposed', { months: monthCount(proposed) }) },
              { value: 'other', label: text('keepOther') },
            ]}
            onPick={setPicked}
          />
        )}
      </Field>
      <Show when={picked() === 'other'}>
        <Field label={text('months')} problem={wrong()}>
          {(control) => (
            <input
              id={control.id}
              type="number"
              min="1"
              max={most}
              step="1"
              inputmode="numeric"
              class={styles.months}
              value={typed()}
              onInput={(event) => setTyped(event.currentTarget.value)}
              aria-describedby={control.describedBy}
              aria-invalid={control.invalid}
            />
          )}
        </Field>
      </Show>
      <Show when={picked() === 'everything'}>
        <p class={styles.muted}>{text('nothingLeaves')}</p>
      </Show>
      <Show when={changed()}>
        <ErrorMessage error={preview.error()} />
        <Show when={preview.data()} fallback={<LoadingRows label={text('previewLoading')} rows={1} />}>
          {(found) => (
            <p role="status">
              <Show when={found().leaving} fallback={text('noneWouldLeave')}>
                {(leaving) => text('wouldLeave', { answers: answersLeaving(leaving()), on: dayOf(leaving().on) })}
              </Show>
            </p>
          )}
        </Show>
      </Show>
      <ErrorMessage error={wrong() ? null : save.error()} />
      <button type="submit" class="quiet" disabled={!canSave() || save.working()}>
        {save.working() ? text('savingMonths') : text('saveMonths')}
      </button>
    </form>
  );
}

/** How long the project keeps its answers: everything, until an owner chooses months. */
export function Keeping(props: { project: string }) {
  const settings = query(() => ({
    key: ['visibility', 'settings', props.project],
    read: (signal) => getVisibilitySettings({ path: { id: props.project }, signal }),
  }));
  const frame = useFrame();
  const isOwner = () => allows({ role: 'owner' }, frame.viewer());
  return (
    <section class="panel" aria-labelledby="visibility-keeping">
      <h2 id="visibility-keeping" class={styles.heading}>
        {text('keeping')}
      </h2>
      <p class={styles.hint}>{text('keepingNote')}</p>
      <ErrorMessage error={settings.error()} />
      <Show when={settings.data()} fallback={<LoadingRows label={text('keepingLoading')} rows={2} />}>
        {(found) => (
          <div class={styles.tracking}>
            <p>{keptLine(found())}</p>
            <Show when={!found().chosen && found().retentionMonths}>
              <p class={styles.muted}>{text('operatorChose')}</p>
            </Show>
            <Show when={found().removedThrough}>{(through) => <p class={styles.muted}>{text('removedLine', { through: dayOf(through()) })}</p>}</Show>
            <Show when={isOwner()} fallback={<p class={styles.muted}>{text('ownersKeep')}</p>}>
              <Choice project={props.project} settings={found()} />
            </Show>
          </div>
        )}
      </Show>
    </section>
  );
}
