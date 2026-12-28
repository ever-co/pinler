// SPDX-License-Identifier: Apache-2.0
import type { SignInProps } from '@ever-pinler/contract-feature';

export default function SignIn(props: SignInProps) {
  return (
    <main id="content" class="center-page">
      <h1>Sign in</h1>
      <button
        type="button"
        onClick={async () => {
          await fetch('/api/session', { method: 'POST' });
          await props.onSignedIn();
        }}
      >
        Continue
      </button>
    </main>
  );
}
