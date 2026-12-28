// SPDX-License-Identifier: Apache-2.0
import { ErrorMessage, focusFirstProblem } from '@ever-pinler/kit-ui';
import { type Plugin, savePluginSettings } from '@ever-pinler/runtime-api-client/platform';
import { mutation } from '@ever-pinler/runtime-data';
import { createEffect, createSignal, For, untrack } from 'solid-js';
import { draftOf, settingsOf } from './form-values.ts';
import { useParts } from './parts.ts';
import styles from './platform.module.css';
import { problemOf } from './problems.ts';
import { SettingField } from './setting-field.tsx';
import { text } from './texts/texts.ts';

/** The settings of a plugin, drawn from its manifest. */
export function SettingsForm(props: { plugin: Plugin }) {
  let form: HTMLFormElement | undefined;
  const parts = useParts();
  const [draft, setDraft] = createSignal(untrack(() => draftOf(props.plugin.settingsForm, props.plugin.settings)));
  const [isSaved, setIsSaved] = createSignal(false);

  function keep(plugin: Plugin) {
    parts.keepPlugin(plugin);
    setDraft(draftOf(plugin.settingsForm, plugin.settings));
    setIsSaved(true);
  }
  function change(name: string, value: string | boolean) {
    setDraft((previous) => ({ ...previous, [name]: value }));
    setIsSaved(false);
  }
  const save = mutation({
    run: () => {
      const settings = settingsOf(props.plugin.settingsForm, draft());
      return savePluginSettings({ path: { id: props.plugin.id }, body: { settings } });
    },
    onDone: keep,
  });
  createEffect(save.error, (error) => {
    if (error && form) focusFirstProblem(form);
  });
  return (
    <form
      ref={(element) => {
        form = element;
      }}
      onSubmit={(event) => {
        event.preventDefault();
        save.start();
      }}
    >
      <h4>{text('settings')}</h4>
      <For each={props.plugin.settingsForm} keyed={(field) => field.name}>
        {(field) => (
          <SettingField
            field={field()}
            value={draft()[field().name] ?? ''}
            problem={problemOf(save.error(), field().name)}
            onChange={(value) => change(field().name, value)}
          />
        )}
      </For>
      <ErrorMessage error={save.error()} />
      <div class={styles.actions}>
        <button type="submit" class="primary" disabled={save.working()}>
          {text('saveSettings')}
        </button>
        <span role="status">{isSaved() && text('savedSettings')}</span>
      </div>
    </form>
  );
}
