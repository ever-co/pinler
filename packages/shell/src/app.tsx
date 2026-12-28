// SPDX-License-Identifier: Apache-2.0
import { type Composition, compose, type Feature } from '@ever-pinler/contract-feature';
import { kitTexts, ReconnectContext } from '@ever-pinler/kit-ui';
import { type Boot, endSession, keptInvitation, readBoot } from '@ever-pinler/runtime-web-client';
import { createRouter, intentPreload } from '@solidjs/router';
import { render } from '@solidjs/web';
import { Errored } from 'solid-js';
import { Announcer, DocumentTitle } from './announcer.tsx';
import { Gate } from './gate.tsx';
import { FailedPage } from './pages/failed.tsx';
import { routesOf } from './routes.tsx';
import { createSession, SessionContext } from './session.tsx';
import { shellTexts } from './texts/texts.ts';

// The session is over whatever the answer is, and a fresh page shows the sign-in screen.
async function reconnect() {
  await endSession().catch(() => undefined);
  window.location.reload();
}

function createApp(boot: Boot, composition: Composition) {
  const Router = createRouter({
    routes: routesOf(composition),
    explicitLinks: true,
    preloadLinks: intentPreload(),
  });
  return function App() {
    const session = createSession(boot, composition);
    return (
      <SessionContext value={session}>
        <ReconnectContext value={() => void reconnect()}>
          <Router>
            {(page) => (
              <>
                <DocumentTitle />
                <Errored fallback={(_error, reset) => <FailedPage onRetry={reset} />}>
                  <Gate>{page.children}</Gate>
                </Errored>
                <Announcer />
              </>
            )}
          </Router>
        </ReconnectContext>
      </SessionContext>
    );
  };
}

/** Opens the app in `root` with exactly these features. */
export async function startApp(root: HTMLElement, features: readonly Feature[]): Promise<void> {
  const composition = compose(features);
  // An invitation nobody came back for goes with the first page that opens after its time.
  keptInvitation();
  await Promise.all([kitTexts.load(), shellTexts.load()]);
  const boot = await readBoot().catch(() => undefined);
  if (boot) {
    const App = createApp(boot, composition);
    render(() => <App />, root);
    return;
  }
  // The server did not answer. The page stays and asks again when the person wants it.
  const stop = render(() => <FailedPage onRetry={tryAgain} />, root);
  function tryAgain() {
    stop();
    void startApp(root, features);
  }
}
