'use client';

import { useEffect, useRef, useState } from 'react';
import Link from 'next/link';
import { LoaderCircle } from 'lucide-react';
import { ApiError, research } from '../lib/client';
import type { LegalPages } from '../lib/legal-pages';
import type { Project } from '../lib/models';
import { keepRequest, pendingRequest, readRequestFromAddress, siteInRequest, solveChallenge } from '../lib/visitor';
import { LegalNotice } from './legal-notice';
import { ProductLogo } from './product-logo';
import styles from './start-workspace.module.css';

type Stage = 'checking' | 'creating' | 'project' | 'opening' | 'failed' | 'unavailable';
const progress: Partial<Record<Stage, string>> = {
  checking: 'Checking this browser…',
  creating: 'Creating your workspace…',
  project: 'Setting up your project…',
  opening: 'Opening Ever SI…'
};

const couldNotOpen = 'Your workspace could not be opened. Try again in a moment.';

function failureText(cause: unknown) {
  if (cause instanceof Error && cause.message) return cause.message;
  return couldNotOpen;
}

class StartRefused extends Error {
  constructor(
    message: string,
    readonly unavailable = false
  ) {
    super(message);
  }
}

async function startVisitor(onStage: (stage: Stage) => void) {
  const offer = await fetch('/api/auth/anonymous', { cache: 'no-store', credentials: 'same-origin' });
  if (offer.status === 404) throw new StartRefused('', true);
  if (!offer.ok) throw new StartRefused(couldNotOpen);
  const { challenge, bits } = await offer.json();
  const proof = await solveChallenge(challenge, bits);
  onStage('creating');
  const started = await fetch('/api/auth/anonymous', {
    method: 'POST',
    cache: 'no-store',
    credentials: 'same-origin',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ challenge, proof })
  });
  if (started.status === 404) throw new StartRefused('', true);
  if (!started.ok) {
    const body = await started.json().catch(() => null);
    if (typeof body?.message === 'string') throw new StartRefused(body.message);
    throw new StartRefused(couldNotOpen);
  }
}

// A link can be opened by anyone, so it adds a project only to the workspace it has just created.
async function projectFor(site: string, mayCreate: boolean) {
  const owned = await research<Project[]>('projects?limit=100');
  const existing = owned.find((project) => project.domain === site);
  if (existing) return existing;
  if (!mayCreate) return null;
  return research<Project>('projects', 'POST', { name: site, domain: site });
}

// Where the request goes next: Ever SI of the site it names, or the project form when it names none.
async function destinationFor(text: string | null, mayCreate: boolean) {
  if (!text) return '/';
  const site = siteInRequest(text);
  if (!site) {
    keepRequest({ text });
    return '/projects/new';
  }
  try {
    const project = await projectFor(site, mayCreate);
    if (!project) {
      keepRequest({ text });
      return '/projects/new';
    }
    keepRequest({ text, projectId: project.id });
    return '/projects/' + encodeURIComponent(project.id) + '/si';
  } catch (cause) {
    const refused = cause instanceof ApiError && (cause.status === 400 || cause.status === 403);
    if (!refused) throw cause;
    keepRequest({ text });
    return '/projects/new';
  }
}

export function StartWorkspace({ signedIn, legal }: { signedIn: boolean; legal: LegalPages }) {
  const [request, setRequest] = useState<string | null>(null);
  const [stage, setStage] = useState<Stage>('checking');
  const [message, setMessage] = useState('');
  const began = useRef(false);

  async function open(text: string | null) {
    setMessage('');
    try {
      if (!signedIn) {
        setStage('checking');
        await startVisitor(setStage);
      }
      setStage('project');
      const destination = await destinationFor(text, !signedIn);
      setStage('opening');
      window.location.replace(destination);
    } catch (cause) {
      if (cause instanceof StartRefused && cause.unavailable) {
        setStage('unavailable');
        return;
      }
      setStage('failed');
      setMessage(failureText(cause));
    }
  }

  useEffect(() => {
    if (began.current) return;
    began.current = true;
    const text = readRequestFromAddress() ?? pendingRequest()?.text ?? null;
    setRequest(text);
    void open(text);
  }, []);

  const working = Boolean(progress[stage]);
  const unavailable = stage === 'unavailable';
  let heading = 'Research workspace';
  if (request) heading = 'Your request';
  let panelHeading = 'Opening your workspace';
  if (unavailable) panelHeading = 'Sign in to continue';
  return (
    <main className={'login-shell ' + styles.shell}>
      <div className="login-brand">
        <ProductLogo />
      </div>
      <div className="login-grid">
        <div className="login-intro">
          <span className="rule" />
          <p>Search and answer intelligence</p>
          <h1>{heading}</h1>
          {request ? (
            <blockquote className={styles.request}>{request}</blockquote>
          ) : (
            <p>Investigate rankings, inspect citations, and prepare evidence-backed plans for your site.</p>
          )}
        </div>
        <section className={'panel login-form ' + styles.card} aria-labelledby="start-heading" aria-busy={working}>
          <h2 id="start-heading">{panelHeading}</h2>
          {working && (
            <p role="status" className={styles.status}>
              <LoaderCircle aria-hidden="true" className={styles.spinner} />
              {progress[stage]}
            </p>
          )}
          {working && !signedIn && (
            <p className={styles.note}>No account needed. Sign up later to keep your work.</p>
          )}
          {stage === 'failed' && (
            <>
              <p role="alert" className="notice error">
                {message}
              </p>
              <div className={styles.actions}>
                <button type="button" className="primary" onClick={() => void open(request)}>
                  Try again
                </button>
                <Link className="button-link" href="/account/sign-in?provider=ever-id">
                  Sign in
                </Link>
              </div>
            </>
          )}
          {unavailable && (
            <>
              <p>This installation opens workspaces for signed-in accounts only.</p>
              <div className={styles.actions}>
                <Link className="button-link primary" href="/account/sign-in?mode=signup">
                  Create an account
                </Link>
                <Link className="button-link" href="/account/sign-in?provider=ever-id">
                  Sign in
                </Link>
              </div>
            </>
          )}
          {!signedIn && <LegalNotice opening="By using this workspace you" pages={legal} />}
        </section>
      </div>
    </main>
  );
}
