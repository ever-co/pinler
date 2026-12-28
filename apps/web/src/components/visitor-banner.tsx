import Link from 'next/link';
import styles from './visitor-banner.module.css';

const dayLength = 24 * 60 * 60 * 1000;

function keptFor(expiresAt: string) {
  const days = Math.max(1, Math.ceil((new Date(expiresAt).getTime() - Date.now()) / dayLength));
  if (days === 1) return 'until tomorrow';
  return 'for ' + days + ' more days';
}

// Shown on every page while a visitor works without an account, so they sign up before the workspace expires.
export function VisitorBanner({ expiresAt }: { expiresAt: string }) {
  return (
    <section className={styles.banner} aria-label="Account">
      <p>
        <strong>You’re working without an account.</strong> This workspace is kept {keptFor(expiresAt)}. Sign up to keep
        it, connect providers and schedule research.
      </p>
      <div className={styles.actions}>
        <Link className="button-link primary" href="/account/sign-in?mode=signup">
          Sign up
        </Link>
        <Link className="button-link" href="/account/sign-in?provider=ever-id">
          Sign in
        </Link>
      </div>
    </section>
  );
}
