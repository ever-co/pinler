'use client';
import { CopyField } from './copy-field';
import styles from './issued-token.module.css';

export function IssuedToken({ label, value, className = styles.token }: { label: string; value: string; className?: string }) {
  return <CopyField label={label} value={value} className={className} type="password" />;
}
