// SPDX-License-Identifier: Apache-2.0
import '@ever-pinler/kit-ui/entry.css';
import { LegalNotice, ProductLogo, SourceDownload, ThemeToggle } from '@ever-pinler/kit-ui';
import { KitGroups } from './groups.tsx';

const legalPages = { terms: 'https://example.com/terms', privacy: 'https://example.com/privacy' };

/** The sign-in page and the offer to join a workspace, loaded with entry.css. */
export default function EntryGroup() {
  return (
    <main class="login-shell welcome-page" data-kit-gallery>
      <div class="login-brand">
        <ProductLogo />
      </div>
      <div class="login-grid">
        <div class="login-intro">
          <span class="rule" aria-hidden="true" />
          <h1>Open Marketing Platform</h1>
          <p>See how people find you in search and AI answers. Find places to list your product and track the results.</p>
        </div>
        <section class="panel login-form" aria-labelledby="login-heading">
          <h2 id="login-heading" tabindex="-1">
            Sign in
          </h2>
          <KitGroups current="/kit/entry" />
          <form method="post" onSubmit={(event) => event.preventDefault()}>
            <label>
              Email
              <input type="email" name="email" autocomplete="email" value="robin@example.com" />
            </label>
            <label>
              Password
              <input type="password" name="password" autocomplete="current-password" />
            </label>
            <button class="primary" type="submit">
              Sign in
            </button>
          </form>
          <div class="join-offer">
            <p>
              Join <strong>Studio Example</strong> as an editor. Editors run research and change projects.
            </p>
            <p class="muted">You keep your own workspace. Switch between them in the menu at the foot of the sidebar.</p>
            <div class="actions">
              <button type="button" class="primary">
                Join workspace
              </button>
              <a href="/kit/entry">Not now</a>
            </div>
          </div>
          <LegalNotice opening="By continuing you" pages={legalPages} />
          <SourceDownload offered />
        </section>
      </div>
      <ThemeToggle />
    </main>
  );
}
