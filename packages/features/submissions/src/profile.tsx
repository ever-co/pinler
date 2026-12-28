// SPDX-License-Identifier: Apache-2.0
import type { SectionProps } from '@ever-pinler/contract-feature';
import { readProfile } from './parts.tsx';
import { ProfilePanel } from './profile-panel.tsx';
import styles from './submissions.module.css';

/** The product profile on its own: what every entry is built from, and the facts of its repository. */
export default function Profile(props: SectionProps) {
  const profile = readProfile(() => props.project.id);
  return (
    <div class={styles.page}>
      <ProfilePanel project={props.project.id} profile={profile} ownPage />
    </div>
  );
}
