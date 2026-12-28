// SPDX-License-Identifier: Apache-2.0
import { CopyField } from '@ever-pinler/kit-ui';
import { text } from '../texts/texts.ts';
import styles from './launch.module.css';
import { Notice } from './notice.tsx';

const command = 'ever-pinler-server open';

/** The way in to an installation with one owner. A one-time address signs them in, so there is no form. */
export function LaunchPage() {
  return (
    <Notice title={text('launchTitle')} hint={text('launchHint')}>
      <CopyField label={text('launchCommand')} value={command} class={styles.command} />
    </Notice>
  );
}
