import type { LegalPages } from '../lib/legal-pages';
import styles from './legal-notice.module.css';

// The links open in a new tab, so what was typed in the form stays.
export function LegalNotice({ opening, pages = {} }: { opening: string; pages?: LegalPages }) {
  const { terms, privacy } = pages;
  if (!terms && !privacy) return null;
  return (
    <p className={styles.notice}>
      {opening}
      {terms && (
        <>
          {' agree to the '}
          <a href={terms} target="_blank" rel="noopener">
            Terms
          </a>
        </>
      )}
      {terms && privacy && ' and'}
      {privacy && (
        <>
          {' acknowledge the '}
          <a href={privacy} target="_blank" rel="noopener">
            Privacy Policy
          </a>
        </>
      )}
      .
    </p>
  );
}
