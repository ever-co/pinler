// SPDX-License-Identifier: Apache-2.0
// The page the website opens with the request a person typed there. It makes them a workspace without an account, and
// goes on to Ever SI with the request. A browser that has a session keeps its workspace.
import { ApiError } from '@ever-pinler/runtime-api-client';
import { Icon, LegalNotice, ProductLogo, ThemeToggle } from '@ever-pinler/kit-ui';
import '@ever-pinler/kit-ui/entry.css';
import { keepRequest, pendingRequest, readRequestFromAddress } from '@ever-pinler/runtime-start-request';
import { type Boot, readBoot, SignInError } from '@ever-pinler/runtime-web-client';
import { createSignal, onSettled, Show } from 'solid-js';
import styles from './start.module.css';
import { destinationOf, StartIsOff, type Step, startVisit } from './start-visit.ts';
import { text } from './texts/texts.ts';

type Stage = Step | 'failed' | 'off';

const steps = { checking: 'stepChecking', creating: 'stepCreating', project: 'stepProject', opening: 'stepOpening' } as const;

const signUp = '/account/sign-in?mode=signup';
const signIn = '/account/sign-in?provider=ever-id';

/** The request, kept at once: the address loses it, and a page read again would not have it. */
function takeRequest(): string | null {
  const request = readRequestFromAddress();
  if (!request) return pendingRequest()?.text ?? null;
  keepRequest({ text: request });
  return request;
}

function explain(cause: unknown): string {
  const isAnswer = cause instanceof SignInError || cause instanceof ApiError;
  if (isAnswer && cause.message) return cause.message;
  return text('startFailed');
}

/** Opening your workspace. */
export default function Start() {
  const request = takeRequest();
  const [stage, setStage] = createSignal<Stage>('checking');
  const [message, setMessage] = createSignal('');
  const [boot, setBoot] = createSignal<Boot>();
  const isNew = () => boot()?.session === 'none';
  const step = () => {
    const current = stage();
    if (current === 'failed' || current === 'off') return undefined;
    return text(steps[current]);
  };

  // Kept over a second try, so a workspace this page made still gets its project.
  let madeHere = false;

  async function open() {
    setStage('checking');
    try {
      const known = await readBoot();
      setBoot(known);
      if (known.session === 'none') {
        await startVisit(setStage);
        madeHere = true;
      }
      setStage('project');
      const destination = await destinationOf(request, madeHere);
      setStage('opening');
      window.location.replace(destination);
    } catch (cause) {
      setMessage(explain(cause));
      setStage(cause instanceof StartIsOff ? 'off' : 'failed');
    }
  }
  onSettled(() => void open());

  return (
    <main id="content" class="login-shell welcome-page">
      <div class="login-brand">
        <ProductLogo />
      </div>
      <div class="login-grid">
        <div class="login-intro">
          <span class="rule" aria-hidden="true" />
          <Show
            when={request}
            fallback={
              <>
                <h1>{text('intro')}</h1>
                <p>{text('introText')}</p>
              </>
            }
          >
            <h1 class={styles.asked}>{text('yourRequest')}</h1>
            <blockquote class={styles.request}>{request}</blockquote>
          </Show>
        </div>
        <section class={`panel login-form ${styles.card}`} aria-labelledby="start-heading" aria-busy={step() ? 'true' : 'false'}>
          <h2 id="start-heading">{stage() === 'off' ? text('startOff') : text('startTitle')}</h2>
          <Show when={step()}>
            {(words) => (
              <p role="status" class={styles.step}>
                <Icon name="loader-circle" class={styles.spinner} />
                {words()}
              </p>
            )}
          </Show>
          <Show when={step() && isNew()}>
            <p class={styles.note}>{text('noAccountNeeded')}</p>
          </Show>
          <Show when={stage() === 'failed'}>
            <p role="alert" class={`notice error ${styles.message}`}>
              {message()}
            </p>
            <div class={styles.actions}>
              <button type="button" class="primary" onClick={() => void open()}>
                {text('tryAgain')}
              </button>
              <a class="button-link" href={signIn}>
                {text('submitSignIn')}
              </a>
            </div>
          </Show>
          <Show when={stage() === 'off'}>
            <p>{text('startOffText')}</p>
            <div class={styles.actions}>
              <a class="button-link primary" href={signUp}>
                {text('createAccount')}
              </a>
              <a class="button-link" href={signIn}>
                {text('submitSignIn')}
              </a>
            </div>
          </Show>
          <Show when={isNew()}>
            <LegalNotice opening={text('byUsing')} pages={boot()?.signIn.legal ?? {}} />
          </Show>
        </section>
      </div>
      <ThemeToggle />
    </main>
  );
}
