// SPDX-License-Identifier: Apache-2.0
// The page a reset mail leads to, and the proof of an address that had two sign-ups: a new password for the token in
// the address. The token leaves the address once it is used.
import { ProductLogo, SourceDownload } from '@ever-pinler/kit-ui';
import '@ever-pinler/kit-ui/entry.css';
import { accountCall, readBoot, SignInError } from '@ever-pinler/runtime-web-client';
import { useNavigate, useSearchParams } from '@solidjs/router';
import { createMemo, createSignal, Loading, Show } from 'solid-js';
import styles from './identity.module.css';
import { text } from './texts/texts.ts';

/** The codes of a token that no longer works. Any other refusal is told in the server's words. */
const linkRefusals = ['INVALID_TOKEN', 'TOKEN_EXPIRED'];

function explain(cause: unknown): string {
  if (cause instanceof SignInError && cause.message && !linkRefusals.includes(cause.code)) return cause.message;
  return text('resetFailed');
}

async function sourceIsOffered(): Promise<boolean> {
  try {
    return (await readBoot()).sourceOffer;
  } catch {
    return false;
  }
}

/** The page stands outside the workspace, so it reads the offer of the source itself. */
function Offer() {
  const offered = createMemo(sourceIsOffered);
  return <SourceDownload offered={offered()} />;
}

/** Reset your password. */
export default function ResetPassword() {
  const [search] = useSearchParams<{ token?: string }>();
  const navigate = useNavigate();
  const [error, setError] = createSignal('');
  const [busy, setBusy] = createSignal(false);
  const [done, setDone] = createSignal(false);
  const token = () => search.token ?? '';

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy()) return;
    const form = new FormData(event.currentTarget as HTMLFormElement);
    const newPassword = String(form.get('password') ?? '');
    if (newPassword !== String(form.get('repeat') ?? '')) {
      setError(text('passwordsDiffer'));
      return;
    }
    setBusy(true);
    setError('');
    try {
      await accountCall('reset-password', { token: token(), newPassword });
      setDone(true);
      navigate('/reset-password', { replace: true });
    } catch (cause) {
      setError(explain(cause));
    } finally {
      setBusy(false);
    }
  }

  return (
    <main id="content" class="login-shell">
      <div class="login-brand">
        <ProductLogo />
      </div>
      <section class={`panel login-form ${styles.card} ${styles.reset}`} aria-labelledby="reset-heading">
        <h1 id="reset-heading">{done() ? text('resetDone') : text('resetTitle')}</h1>
        <Show
          when={!done()}
          fallback={
            <p role="status" class={styles.message}>
              {text('resetDoneText')}
            </p>
          }
        >
          <Show when={token()} fallback={<p role="alert">{text('resetIncomplete')}</p>}>
            <form method="post" class={styles.form} onSubmit={submit}>
              <label>
                {text('newPassword')}
                <input type="password" name="password" required minlength="12" maxlength="128" autocomplete="new-password" />
              </label>
              <label>
                {text('repeatPassword')}
                <input type="password" name="repeat" required minlength="12" maxlength="128" autocomplete="new-password" />
              </label>
              <Show when={error()}>
                <p role="alert" class="notice error">
                  {error()}
                </p>
              </Show>
              <button type="submit" class="primary" disabled={busy()}>
                {busy() ? text('updating') : text('updatePassword')}
              </button>
            </form>
          </Show>
        </Show>
        <div class={styles.links}>
          <a class="text-link" href="/">
            {text('backToSignInLink')}
          </a>
        </div>
        <Loading fallback={null}>
          <Offer />
        </Loading>
      </section>
    </main>
  );
}
