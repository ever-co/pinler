'use client';

import { useEffect, useRef, useState, type FormEvent } from 'react';
import Link from 'next/link';
import { useRouter } from 'next/navigation';
import { ArrowRight } from 'lucide-react';
import { request } from '../lib/client';
import {
  AccountError,
  accountRequest,
  providerDestination,
  returnPath,
  type LoginMethods
} from './login-account';
import { LegalNotice } from './legal-notice';
import { ProductLogo } from './product-logo';
import { SourceDownload } from './source-download';
import styles from './login.module.css';

type Mode = 'signin' | 'signup' | 'magic' | 'forgot' | 'key' | 'sent' | 'demo';
type DemoRole = { id: string; label: string; description: string };
export type DemoChoice = { resetHours: number; roles: DemoRole[] };
const standalone: LoginMethods = { everId: false, emailPassword: false, magicLink: false, social: [] };
const providerNames = { google: 'Google', github: 'GitHub', facebook: 'Facebook', linkedin: 'LinkedIn' };
const titles: Record<Mode, string> = {
  signin: 'Sign in to your workspace',
  signup: 'Create an account',
  magic: 'Email me a sign-in link',
  forgot: 'Reset your password',
  key: 'Connect to your workspace',
  sent: 'Check your inbox',
  demo: 'Open the demo'
};
const submitLabels: Partial<Record<Mode, string>> = {
  signin: 'Sign in',
  signup: 'Create account',
  magic: 'Send sign-in link',
  forgot: 'Send reset link',
  key: 'Connect'
};
// The account page is the door from the website. After signing in there, the person lands in the workspace.
function signedInDestination() {
  if (window.location.pathname === '/account/sign-in') return '/';
  return returnPath();
}
const mailbox = {
  magic: 'If this address can sign in, you’ll receive a sign-in link.',
  signup: 'If this address can be registered, you’ll receive an email to verify it.',
  forgot: 'If an account uses this address, you’ll receive a password reset link.'
};

function firstMode(methods: LoginMethods, demo: DemoChoice | null): Mode {
  const federated = methods.everId || methods.social.length > 0;
  if (demo) return 'demo';
  if (federated || methods.emailPassword) return 'signin';
  return methods.magicLink ? 'magic' : 'key';
}

type LoginProps = { methods?: LoginMethods; demo?: DemoChoice | null; mayStart?: boolean };

export function Login({ methods = standalone, demo = null, mayStart = false }: LoginProps) {
  const federated = methods.everId || methods.social.length > 0;
  const accounts = federated || methods.emailPassword || methods.magicLink;
  const first = firstMode(methods, demo);
  const [mode, setMode] = useState<Mode>(first);
  const [email, setEmail] = useState('');
  const [error, setError] = useState('');
  const [message, setMessage] = useState('');
  const [busy, setBusy] = useState(false);
  const title = useRef<HTMLHeadingElement>(null);
  const router = useRouter();

  const started = useRef(false);
  useEffect(() => {
    const search = new URLSearchParams(window.location.search);
    if (search.has('error') || search.has('authError')) {
      setError('Sign-in could not be completed. Try a method you already use. To connect another provider, open Sign-in methods in your workspace.');
      return;
    }
    // Links from the website open the chosen door at once: ?provider=ever-id signs in, ?mode=signup registers.
    if (started.current) return;
    started.current = true;
    const wantsSignUp = search.get('mode') === 'signup';
    const wantsEverId = search.get('provider') === 'ever-id';
    if (wantsSignUp && methods.emailPassword) {
      setMode('signup');
      return;
    }
    if ((wantsSignUp || wantsEverId) && methods.everId) void social('ever-id', wantsSignUp);
  }, []);

  function show(next: Mode) {
    setError('');
    setMode(next);
    requestAnimationFrame(() => title.current?.focus());
  }
  function confirmInbox(text: string) {
    setMessage(text);
    show('sent');
  }
  async function social(provider: string, registration = false) {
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
        disableRedirect: true
      };
      if (registration) request.additionalParams = { prompt: 'create' };
      const result = await accountRequest('sign-in/social', request);
      window.location.assign(providerDestination(result?.url));
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : 'Could not open the sign-in provider.');
      setBusy(false);
    }
  }
  async function openRole(role: string) {
    setBusy(true);
    setError('');
    try {
      await request('/api/demo-session', 'POST', { role });
      router.refresh();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : 'The demo could not be opened.');
      setBusy(false);
    }
  }
  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    const form = new FormData(event.currentTarget);
    const address = String(form.get('email') ?? '').trim();
    const password = String(form.get('password') ?? '');
    const callbackURL = returnPath();
    setError('');
    setBusy(true);
    try {
      switch (mode) {
        case 'key':
          await request('/api/session', 'POST', { token: String(form.get('token') ?? '').trim() });
          router.refresh();
          break;
        case 'signin':
          await accountRequest('sign-in/email', { email: address, password, callbackURL });
          router.refresh();
          break;
        case 'signup':
          await accountRequest('sign-up/email', {
            name: String(form.get('name') ?? '').trim(),
            email: address,
            password,
            callbackURL
          });
          confirmInbox(mailbox.signup);
          break;
        case 'magic':
          await accountRequest('sign-in/magic-link', { email: address, callbackURL });
          confirmInbox(mailbox.magic);
          break;
        case 'forgot':
          await accountRequest('request-password-reset', {
            email: address,
            redirectTo: '/reset-password'
          });
          confirmInbox(mailbox.forgot);
          break;
      }
    } catch (cause) {
      if (
        cause instanceof AccountError &&
        mode === 'signup' &&
        ['USER_ALREADY_EXISTS', 'USER_ALREADY_EXISTS_USE_ANOTHER_EMAIL'].includes(cause.code)
      ) {
        confirmInbox(mailbox.signup);
      } else if (cause instanceof AccountError && cause.code === 'EMAIL_NOT_VERIFIED') {
        confirmInbox('Check your inbox for the link to verify your email address.');
      } else {
        setError(cause instanceof Error ? cause.message : 'Could not complete the request.');
      }
    } finally {
      setBusy(false);
    }
  }

  const hasForm = mode !== 'sent' && mode !== 'demo' && (mode !== 'signin' || methods.emailPassword);
  const alternative = (next: Mode, label: string) => (
    <button type="button" className={styles.link} disabled={busy} onClick={() => show(next)}>
      {label}
    </button>
  );

  return (
    <main className={'login-shell ' + styles.shell}>
      <div className="login-brand">
        <ProductLogo />
      </div>
      <div className="login-grid">
        <div className="login-intro">
          <span className="rule" />
          <p>Search and answer intelligence</p>
          <h1>Research workspace</h1>
          <p>
            Investigate rankings, inspect citations, and prepare evidence-backed plans for your site.
          </p>
        </div>
        <section className={'panel login-form ' + styles.card} aria-labelledby="login-heading">
          <h2 id="login-heading" ref={title} tabIndex={-1}>
            {titles[mode]}
          </h2>
          {mode === 'key' && <p>Use the access key issued by your Pinler administrator.</p>}
          {mode === 'demo' && demo && (
            <>
              <p>
                Choose a role to open its workspace. Every site and answer in it is invented, and the data is replaced
                every {demo.resetHours} hours.
              </p>
              <div className={styles.roles}>
                {demo.roles.map((role) => (
                  <button key={role.id} type="button" className={styles.role} disabled={busy} onClick={() => openRole(role.id)}>
                    <span className={styles.roleName}>
                      {role.label}
                      <ArrowRight aria-hidden="true" />
                    </span>
                    <span className={styles.roleText}>{role.description}</span>
                  </button>
                ))}
              </div>
            </>
          )}
          {mode === 'sent' && (
            <p role="status" className={styles.message}>
              {message}
            </p>
          )}
          {mode === 'signin' && federated && (
            <div className={styles.methods}>
              {methods.everId && (
                <button
                  type="button"
                  className={'primary ' + styles.ever}
                  disabled={busy}
                  onClick={() => social('ever-id')}
                  aria-label="Sign in with Ever ID"
                >
                  <span className={styles.star} aria-hidden="true" />
                  Sign in with
                  <span className={styles.wordmark} aria-hidden="true" />
                </button>
              )}
              {methods.everId && (
                <button
                  type="button"
                  className={styles.create}
                  disabled={busy}
                  onClick={() => social('ever-id', true)}
                >
                  Create your Ever ID
                </button>
              )}
              {methods.social.length > 0 && (
                <div className={styles.social}>
                  {methods.social.map((id) => (
                    <button
                      key={id}
                      type="button"
                      disabled={busy}
                      onClick={() => social(id)}
                      aria-label={'Sign in with ' + providerNames[id]}
                    >
                      {providerNames[id]}
                    </button>
                  ))}
                </div>
              )}
              {methods.emailPassword && <span className={styles.or}>or sign in with email</span>}
            </div>
          )}
          {hasForm && (
            // Sent before the page script runs, a GET form would put the key or password in the address and logs.
            <form key={mode} method="post" onSubmit={submit} className={styles.form}>
              {mode === 'key' ? (
                <label>
                  Workspace access key
                  <input
                    type="password"
                    name="token"
                    required
                    minLength={32}
                    maxLength={512}
                    autoComplete="current-password"
                  />
                </label>
              ) : (
                <>
                  {mode === 'signup' && (
                    <label>
                      Name
                      <input name="name" autoComplete="name" required />
                    </label>
                  )}
                  <label>
                    Email address
                    <input
                      name="email"
                      type="email"
                      autoComplete="email"
                      required
                      defaultValue={email}
                      onChange={(e) => setEmail(e.target.value)}
                    />
                  </label>
                  {(mode === 'signin' || mode === 'signup') && (
                    <label>
                      Password
                      <input
                        type="password"
                        name="password"
                        required
                        minLength={mode === 'signup' ? 8 : undefined}
                        autoComplete={mode === 'signup' ? 'new-password' : 'current-password'}
                      />
                    </label>
                  )}
                </>
              )}
              <button className="primary" type="submit" disabled={busy}>
                {busy ? 'Please wait…' : submitLabels[mode]}
                <ArrowRight aria-hidden="true" />
              </button>
            </form>
          )}
          {error && (
            <p role="alert" className={'notice error ' + styles.message}>
              {error}
            </p>
          )}
          {methods.emailPassword && mode === 'signin' && (
            <div className={styles.links}>
              {alternative('signup', 'Create an account')}
              {alternative('forgot', 'Forgot password?')}
            </div>
          )}
          {mayStart && mode === first && (
            <div className={styles.start}>
              <Link className="button-link" href="/start">
                Start without an account
              </Link>
              <p>Sign up later to keep your work.</p>
            </div>
          )}
          {demo && (
            <div className={styles.switches}>
              {mode === 'demo' && alternative('key', 'Use a workspace access key')}
              {mode !== 'demo' && alternative('demo', 'Back to the demo roles')}
            </div>
          )}
          {accounts && !demo && (
            <div className={styles.switches}>
              {mode === first &&
                methods.magicLink &&
                mode !== 'magic' &&
                alternative('magic', 'Email me a sign-in link')}
              {mode !== first && alternative(first, 'Back to sign in')}
              {mode === first && alternative('key', 'Use a workspace access key')}
            </div>
          )}
          <div className={styles.legal}>
            <LegalNotice opening="By continuing you" pages={methods.legal} />
          </div>
          <SourceDownload />
        </section>
      </div>
    </main>
  );
}
