'use client';

import { ArrowUpRight } from 'lucide-react';
import styles from './demo-notice.module.css';

export type DemoSession = { role: string; resetHours: number; signUpUrl: string };

export function DemoNotice({ role, resetHours, signUpUrl, onSwitch }: DemoSession & { onSwitch: () => void }) {
  return (
    <section className={'notice ' + styles.notice} aria-label="Demo workspace">
      <p>
        <strong>Demo workspace.</strong> You are the {role}. Every site, answer and report here is invented and is
        replaced every {resetHours} hours.
      </p>
      <div className={styles.actions}>
        <a href={signUpUrl} className={styles.create}>
          Create your workspace
          <ArrowUpRight aria-hidden="true" />
        </a>
        <button type="button" className={styles.switch} onClick={onSwitch}>
          Switch role
        </button>
      </div>
    </section>
  );
}
