'use client';

import { useState, type FormEvent } from 'react';
import { accountRequest } from './login-account';
import { ProductLogo } from './product-logo';
import { SourceDownload } from './source-download';
import styles from './login.module.css';

export function ResetPassword({ token }: { token: string }) {
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState(false);
  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    const form = new FormData(event.currentTarget);
    const newPassword = String(form.get('password') ?? '');
    if (newPassword !== String(form.get('repeat') ?? '')) {
      setError('The passwords must match.');
      return;
    }
    setBusy(true);
    setError('');
    try {
      await accountRequest('reset-password', { token, newPassword });
      window.history.replaceState(null, '', '/reset-password');
      setDone(true);
    } catch {
      setError(
        'Could not reset your password. This link may have expired. Request a new link from sign-in.'
      );
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className={'login-shell ' + styles.shell}>
      <div className="login-brand">
        <ProductLogo />
      </div>
      <section
        className={'panel login-form ' + styles.card + ' ' + styles.reset}
        aria-labelledby="reset-heading"
      >
        <h1 id="reset-heading">{done ? 'Password updated' : 'Reset your password'}</h1>
        {done ? (
          <p role="status">Sign in with your new password.</p>
        ) : !token ? (
          <p role="alert">This reset link is incomplete or expired. Request a new link from sign-in.</p>
        ) : (
          <form method="post" onSubmit={submit} className={styles.form}>
            <label>
              New password
              <input
                type="password"
                name="password"
                required
                minLength={8}
                autoComplete="new-password"
              />
            </label>
            <label>
              Confirm new password
              <input type="password" name="repeat" required minLength={8} autoComplete="new-password" />
            </label>
            {error && (
              <p role="alert" className="notice error">
                {error}
              </p>
            )}
            <button type="submit" className="primary" disabled={busy}>
              {busy ? 'Updating…' : 'Update password'}
            </button>
          </form>
        )}
        <div className={styles.links}>
          <a href="/">Back to sign in</a>
        </div>
        <SourceDownload />
      </section>
    </main>
  );
}
