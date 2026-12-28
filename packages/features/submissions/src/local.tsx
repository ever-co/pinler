// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { LocalListingsPanel } from './local-listings.tsx';
import styles from './submissions.module.css';

/** The business on local directories: its details, the listings the person added and those still to add. */
export default function Local(props: SectionProps) {
  return (
    <div class={styles.page}>
      <LocalListingsPanel project={props.project.id} />
    </div>
  );
}
