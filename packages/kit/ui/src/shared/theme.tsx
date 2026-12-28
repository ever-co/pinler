// SPDX-License-Identifier: Apache-2.0
import { applyTheme, isDarkNow, watchTheme } from '@ever-pinler/kit-tokens/theme';
import { createSignal, onSettled, Show } from 'solid-js';
import { Icon } from '../icon.tsx';
import { text } from '../texts/texts.ts';
import styles from './theme.module.css';

/**
 * The theme as one icon button: it switches between light and dark. "System" is a choice of the Preferences page;
 * while it holds, the button shows what the device shows, and one press leaves it for the other theme.
 */
export function ThemeToggle(props: { class?: string }) {
  const [dark, setDark] = createSignal(false);
  onSettled(() => {
    const read = () => setDark(isDarkNow());
    read();
    return watchTheme(read);
  });
  const label = () => (dark() ? text('toLightTheme') : text('toDarkTheme'));
  function flip() {
    const next = dark() ? 'light' : 'dark';
    applyTheme(next);
    setDark(next === 'dark');
  }
  return (
    <button type="button" class={[styles.toggle, props.class]} aria-label={label()} title={label()} onClick={flip}>
      <Show when={dark()} fallback={<Icon name="moon" />}>
        <Icon name="sun" />
      </Show>
    </button>
  );
}
