// SPDX-License-Identifier: Apache-2.0
// The preferences of the person in this browser: the theme, where the App Launcher stands, and single keys. Ported from Ever Platform
// (`ever-co/platform`, `packages/shell/app-shell/src/PreferencesPage.tsx` and `ThemeSwitch.tsx` at 26429b81).
import { applyTheme, Icon, type IconName, NamedSwitch, readTheme, type ThemeChoice, watchTheme } from '@ever-pinler/kit-ui';
import type { JSX } from '@solidjs/web';
import { createSignal, For, onSettled, Show } from 'solid-js';
import { text } from '../texts/texts.ts';
import { useEverApps } from '../workspace/app-launcher.tsx';
import { singleKeys, switchSingleKeys } from '../workspace/kept.ts';
import {
  chooseLauncherPlacement,
  type LauncherPlacement,
  launcherPlacement,
  launcherPlacements,
} from '../workspace/launcher-placement.ts';
import styles from './preferences.module.css';

const themes = [
  { value: 'light', label: 'themeLight', icon: 'sun' },
  { value: 'dark', label: 'themeDark', icon: 'moon' },
  { value: 'system', label: 'themeSystem', icon: 'monitor' },
] as const satisfies readonly { value: ThemeChoice; label: string; icon: IconName }[];

const placements = {
  sidebar: 'launcherSidebar',
  header: 'launcherHeader',
  rail: 'launcherRail',
} as const satisfies Record<LauncherPlacement, string>;

function Group(props: { title: string; hint: string; children: JSX.Element }) {
  return (
    <fieldset class={styles.group}>
      <legend class={styles.legend}>{props.title}</legend>
      <p class={styles.hint}>{props.hint}</p>
      <div class={styles.choices}>{props.children}</div>
    </fieldset>
  );
}

export function PreferencesPage() {
  const [theme, setTheme] = createSignal<ThemeChoice>('system');
  onSettled(() => {
    const read = () => setTheme(readTheme());
    read();
    return watchTheme(read);
  });
  const apps = useEverApps();
  return (
    <div class="section-content">
      <Group title={text('theme')} hint={text('themeHint')}>
        <For each={themes}>
          {(choice) => (
            <label class={styles.choice}>
              <input
                type="radio"
                name="theme"
                value={choice.value}
                checked={theme() === choice.value}
                onChange={() => {
                  applyTheme(choice.value);
                  setTheme(choice.value);
                }}
              />
              <Icon name={choice.icon} />
              {text(choice.label)}
            </label>
          )}
        </For>
      </Group>
      <Show when={apps()}>
        <Group title={text('launcherPlace')} hint={text('launcherPlaceHint')}>
          <For each={launcherPlacements}>
            {(placement) => (
              <label class={styles.choice}>
                <input
                  type="radio"
                  name="launcher"
                  value={placement}
                  checked={launcherPlacement() === placement}
                  onChange={() => chooseLauncherPlacement(placement)}
                />
                {text(placements[placement])}
              </label>
            )}
          </For>
        </Group>
      </Show>
      <section class={styles.group} aria-labelledby="preferences-keyboard">
        <h2 id="preferences-keyboard" class={styles.legend}>
          {text('keyboard')}
        </h2>
        <p class={styles.hint}>{text('keyboardHint')}</p>
        <div class={styles.single}>
          <NamedSwitch name={text('singleKeys')} line={text('singleKeysHint')} on={singleKeys()} onSwitch={switchSingleKeys} />
        </div>
      </section>
      <p class={styles.hint}>{text('preferencesHere')}</p>
    </div>
  );
}
