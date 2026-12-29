// SPDX-License-Identifier: Apache-2.0
// The sign-in card at every address a person without a session opens: the providers, a password, a mail link, a new
// account, a forgotten password, a workspace key and the roles of a demo, in the words of the old card.
import type { SignInProps } from '@ever-pinler/contract-feature';
import { LegalNotice, ProductLogo, SourceDownload, ThemeToggle } from '@ever-pinler/kit-ui';
import '@ever-pinler/kit-ui/entry.css';
import { accountCall, openDemoSession, openKeySession, type SignIn, SignInError } from '@ever-pinler/runtime-web-client';
import { useNavigate } from '@solidjs/router';
import { createSignal, onSettled, Show } from 'solid-js';
import { providerDestination, returnPath, signedInDestination } from './account.ts';
import { CardForm, type FormMode } from './card-form.tsx';
import { DemoRoles } from './demo.tsx';
import styles from './identity.module.css';
import { Providers } from './providers.tsx';
import { StartOffer } from './start-offer.tsx';
import { text } from './texts/texts.ts';

type Mode = FormMode | 'sent' | 'demo';
type Methods = SignIn['methods'];

const titles = {
  signin: 'titleSignIn',
  signup: 'titleSignUp',
  magic: 'titleMagic',
  forgot: 'titleForgot',
  key: 'titleKey',
  sent: 'titleSent',
  demo: 'titleDemo',
} as const;

const alreadyThere = ['USER_ALREADY_EXISTS', 'USER_ALREADY_EXISTS_USE_ANOTHER_EMAIL'];

function hasProviders(methods: Methods): boolean {
  return methods.everId || methods.social.length > 0;
}

function hasAccounts(methods: Methods): boolean {
  return hasProviders(methods) || methods.emailPassword || methods.magicLink;
}

/** The mode a card opens in: the demo where there is one, otherwise what this installation offers first. */
export function firstMode(signIn: SignIn): Mode {
  if (signIn.demoRoles.length > 0) return 'demo';
  if (hasProviders(signIn.methods) || signIn.methods.emailPassword) return 'signin';
  if (signIn.methods.magicLink) return 'magic';
  return 'key';
}

/** The server's sentence; a refusal without one, or a failure that is no refusal, in the card's own words. */
function messageOf(cause: unknown): string {
  if (cause instanceof SignInError && !cause.message) return text('requestRefused');
  if (cause instanceof Error && cause.message) return cause.message;
  return text('requestFailed');
}

function valueOf(form: FormData, name: string): string {
  return String(form.get(name) ?? '');
}

/** The sign-in card. */
export default function SignInCard(props: SignInProps) {
  const navigate = useNavigate();
  const first = () => firstMode(props.signIn);
  const isDemo = () => props.signIn.demoRoles.length > 0;
  const [mode, setMode] = createSignal<Mode>(() => firstMode(props.signIn));
  const [error, setError] = createSignal('');
  const [sent, setSent] = createSignal('');
  const [email, setEmail] = createSignal('');
  const [busy, setBusy] = createSignal(false);
  let heading: HTMLHeadingElement | undefined;

  function show(next: Mode) {
    setError('');
    setMode(next);
    requestAnimationFrame(() => heading?.focus());
  }

  function confirmInbox(message: string) {
    setSent(message);
    show('sent');
  }

  async function signedIn() {
    const destination = signedInDestination();
    await props.onSignedIn();
    if (destination !== returnPath()) navigate(destination, { replace: true });
  }

  async function openProvider(provider: string, registration: boolean) {
    setBusy(true);
    setError('');
    try {
      const callbackURL = signedInDestination();
      const failure = new URL(callbackURL, window.location.origin);
      failure.searchParams.set('error', 'sign_in_failed');
      const request: Record<string, unknown> = {
        provider,
        callbackURL,
        errorCallbackURL: failure.pathname + failure.search + failure.hash,
        disableRedirect: true,
      };
      if (registration) request.additionalParams = { prompt: 'create' };
      const answer = await accountCall<{ url?: unknown }>('sign-in/social', request);
      window.location.assign(providerDestination(answer?.url));
    } catch (cause) {
      setError(cause instanceof Error && cause.message ? cause.message : text('providerFailed'));
      setBusy(false);
    }
  }

  async function openRole(role: string) {
    setBusy(true);
    setError('');
    try {
      await openDemoSession(role);
      await signedIn();
    } catch (cause) {
      setError(cause instanceof Error && cause.message ? cause.message : text('demoFailed'));
    } finally {
      setBusy(false);
    }
  }

  // Links from the website open the chosen door at once: ?provider=ever-id signs in, ?mode=signup registers. A failed
  // return from a provider says so instead.
  onSettled(() => {
    const search = new URLSearchParams(window.location.search);
    if (search.has('error') || search.has('authError')) {
      setError(text('failedSignIn'));
      return;
    }
    const methods = props.signIn.methods;
    const wantsSignUp = search.get('mode') === 'signup';
    const wantsEverId = search.get('provider') === 'ever-id';
    if (wantsSignUp && methods.emailPassword) {
      setMode('signup');
      return;
    }
    if ((wantsSignUp || wantsEverId) && methods.everId) void openProvider('ever-id', wantsSignUp);
  });

  async function sendForm(current: FormMode, form: FormData) {
    const email = valueOf(form, 'email').trim();
    const password = valueOf(form, 'password');
    const callbackURL = returnPath();
    switch (current) {
      case 'key':
        await openKeySession(valueOf(form, 'token').trim());
        await signedIn();
        return;
      case 'signin':
        await accountCall('sign-in/email', { email, password, callbackURL });
        await signedIn();
        return;
      case 'signup': {
        const name = valueOf(form, 'name').trim();
        await accountCall('sign-up/email', { name, email, password, callbackURL });
        confirmInbox(text('sentSignUp'));
        return;
      }
      case 'magic':
        await accountCall('sign-in/magic-link', { email, callbackURL });
        confirmInbox(text('sentMagic'));
        return;
      case 'forgot':
        await accountCall('request-password-reset', { email, redirectTo: '/reset-password' });
        confirmInbox(text('sentForgot'));
        return;
    }
  }

  function explain(current: FormMode, cause: unknown) {
    const known = cause instanceof SignInError;
    if (known && current === 'signup' && alreadyThere.includes(cause.code)) {
      confirmInbox(text('sentSignUp'));
      return;
    }
    if (known && cause.code === 'EMAIL_NOT_VERIFIED') {
      confirmInbox(text('sentProof'));
      return;
    }
    setError(messageOf(cause));
  }

  async function submit(current: FormMode, form: FormData) {
    if (busy()) return;
    setError('');
    setBusy(true);
    try {
      await sendForm(current, form);
    } catch (cause) {
      explain(current, cause);
    } finally {
      setBusy(false);
    }
  }

  const formMode = (): FormMode | undefined => {
    const current = mode();
    if (current === 'sent' || current === 'demo') return undefined;
    if (current === 'signin' && !props.signIn.methods.emailPassword) return undefined;
    return current;
  };

  // At the front door only: a person sent to another address came for what is there.
  const mayStart = () => !isDemo() && hasAccounts(props.signIn.methods) && window.location.pathname === '/';

  const alternative = (next: Mode, label: string) => (
    <button type="button" class="text-button" disabled={busy()} onClick={() => show(next)}>
      {label}
    </button>
  );

  return (
    <main id="content" class="login-shell welcome-page">
      <div class="login-brand">
        <ProductLogo />
      </div>
      <div class="login-grid">
        <div class="login-intro">
          <span class="rule" aria-hidden="true" />
          <h1>{text('intro')}</h1>
          <p>{text('introText')}</p>
        </div>
        <section class={`panel login-form ${styles.card}`} aria-labelledby="login-heading">
          <h2 id="login-heading" ref={heading} tabindex="-1">
            {text(titles[mode()])}
          </h2>
          <Show when={mode() === 'key'}>
            <p>{text('keyHint')}</p>
          </Show>
          <Show when={mode() === 'demo'}>
            <DemoRoles roles={props.signIn.demoRoles} busy={busy()} onOpen={(role) => void openRole(role)} />
          </Show>
          <Show when={mode() === 'sent'}>
            <p role="status" class={styles.message}>
              {sent()}
            </p>
          </Show>
          <Show when={mode() === 'signin' && hasProviders(props.signIn.methods)}>
            <Providers
              methods={props.signIn.methods}
              busy={busy()}
              onOpen={(provider, registration) => void openProvider(provider, registration)}
            />
          </Show>
          <Show when={formMode()}>
            {(current) => (
              <CardForm
                mode={current()}
                busy={busy()}
                email={email()}
                onEmail={setEmail}
                onSubmit={(form) => void submit(current(), form)}
              />
            )}
          </Show>
          <Show when={error()}>
            <p role="alert" class={`notice error ${styles.message}`}>
              {error()}
            </p>
          </Show>
          <Show when={props.signIn.methods.emailPassword && mode() === 'signin'}>
            <div class={styles.links}>
              {alternative('signup', text('createAccount'))}
              {alternative('forgot', text('forgotPassword'))}
            </div>
          </Show>
          <Show when={mayStart() && mode() === first()}>
            <StartOffer />
          </Show>
          <Show when={isDemo()}>
            <div class={styles.switches}>
              <Show when={mode() === 'demo'} fallback={alternative('demo', text('backToRoles'))}>
                {alternative('key', text('useKey'))}
              </Show>
            </div>
          </Show>
          <Show when={!isDemo() && hasAccounts(props.signIn.methods)}>
            <div class={styles.switches}>
              <Show when={mode() === first() && props.signIn.methods.magicLink && mode() !== 'magic'}>
                {alternative('magic', text('sendLink'))}
              </Show>
              <Show when={mode() !== first()}>{alternative(first(), text('backToSignIn'))}</Show>
              <Show when={mode() === first()}>{alternative('key', text('useKey'))}</Show>
            </div>
          </Show>
          <div class={styles.legal}>
            <LegalNotice opening={text('byContinuing')} pages={props.signIn.legal} />
          </div>
          <SourceDownload offered={props.sourceOffer} />
        </section>
      </div>
      <ThemeToggle />
    </main>
  );
}
