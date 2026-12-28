// SPDX-License-Identifier: Apache-2.0
// What the articles of a project cover. The form is open from the start until something was saved.
import { createMayChange } from '@ever-pinler/contract-feature/view';
import { ErrorMessage, LoadingRows } from '@ever-pinler/kit-ui';
import { type ContentSettings, getContentSettings } from '@ever-pinler/runtime-api-client/api';
import { query } from '@ever-pinler/runtime-data';
import { createSignal, For, Show } from 'solid-js';
import styles from '../content.module.css';
import { focusWhenShown } from '../focus.ts';
import { keys } from '../keys.ts';
import { externalLinksLabel, paceLabel } from '../lib/settings.ts';
import { text } from '../texts/texts.ts';
import { SettingsForm } from './settings-form.tsx';

const listed = (entries: readonly string[], none: string) => entries.join(', ') || none;

function factsOf(settings: ContentSettings) {
  return [
    { name: text('audience'), value: settings.audience || text('audienceNotSet') },
    { name: text('covers'), value: listed(settings.cover, text('coversAny')) },
    { name: text('avoids'), value: listed(settings.avoid, text('avoidsNothing')) },
    { name: text('neverNames'), value: listed(settings.excludedCompetitors, text('neverNamesNobody')) },
    { name: text('pace'), value: paceLabel(settings.paceCount, settings.pacePeriod) },
    { name: text('autopilot'), value: settings.autopilot ? text('autopilotOn') : text('autopilotOff') },
    { name: text('otherSites'), value: externalLinksLabel(settings) },
  ];
}

function SavedSettings(props: { settings: ContentSettings }) {
  return (
    <dl class={`metadata ${styles.facts}`}>
      <For each={factsOf(props.settings)}>
        {({ name, value }) => (
          <div>
            <dt>{name}</dt>
            <dd>{value}</dd>
          </div>
        )}
      </For>
    </dl>
  );
}

function EditButton(props: { focused: boolean; onEdit: () => void }) {
  return (
    <button type="button" class="text-button" ref={focusWhenShown(() => props.focused)} onClick={() => props.onEdit()}>
      {text('editSettings')}
    </button>
  );
}

export function Settings(props: { project: string }) {
  const settings = query(() => ({
    key: keys.settings(props.project),
    read: (signal) => getContentSettings({ path: { id: props.project }, signal }),
  }));
  const [editing, setEditing] = createSignal(false);
  // The button takes the focus back when the form closes, and not when the page opens.
  const [wasOpen, setWasOpen] = createSignal(false);
  const neverSaved = () => settings.data()?.revision === 0;
  const mayChange = createMayChange();
  const open = () => mayChange() && (editing() || neverSaved());
  function change(next: boolean) {
    setWasOpen(true);
    setEditing(next);
  }
  return (
    <section class="panel" aria-labelledby="content-settings-title">
      <div class="panel-title">
        <h2 id="content-settings-title">{text('settingsTitle')}</h2>
        <Show when={settings.data() && mayChange() && !open()}>
          <EditButton focused={wasOpen()} onEdit={() => change(true)} />
        </Show>
      </div>
      <ErrorMessage error={settings.error()} />
      <Show when={settings.loading()}>
        <LoadingRows label={text('loadingSettings')} rows={3} />
      </Show>
      <Show when={neverSaved() && mayChange()}>
        <p class={styles.intro}>{text('settingsIntro')}</p>
      </Show>
      <Show when={settings.data()}>
        {(saved) => (
          <Show when={open()} fallback={<SavedSettings settings={saved()} />}>
            <SettingsForm project={props.project} settings={saved()} neverSaved={neverSaved()} onClose={() => change(false)} />
          </Show>
        )}
      </Show>
    </section>
  );
}
