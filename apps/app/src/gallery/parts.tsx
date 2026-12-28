// SPDX-License-Identifier: Apache-2.0
import {
  BrokenPart,
  CheckList,
  CopyButton,
  CopyField,
  Empty,
  ErrorMessage,
  IssuedToken,
  LegalNotice,
  PageState,
  type PageStateName,
  ProductLogo,
  ProjectLink,
  ReconnectContext,
  SectionPages,
  Source,
  SourceDownload,
  Status,
} from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import { createSignal, For, Show } from 'solid-js';
import { KitGroups, Specimen } from './groups.tsx';

const legalForms = [
  { name: 'Terms and Privacy Policy', pages: { terms: 'https://example.com/terms', privacy: 'https://example.com/privacy' } },
  { name: 'Terms only', pages: { terms: 'https://example.com/terms' } },
  { name: 'Privacy Policy only', pages: { privacy: 'https://example.com/privacy' } },
  { name: 'Neither: nothing is drawn', pages: {} },
];

function Errors() {
  const [reconnected, setReconnected] = createSignal(false);
  const [retried, setRetried] = createSignal(false);
  return (
    <Specimen name="Errors" classes="notice error, text-button">
      <ErrorMessage error={new ApiError('Choose a market.', 422)} />
      <ErrorMessage error="broken" />
      {/* The gallery hands in its own reconnect, so the button ends no session here. */}
      <ReconnectContext value={() => setReconnected(true)}>
        <ErrorMessage error={new ApiError('Reconnect to your workspace.', 401)} />
      </ReconnectContext>
      <Show when={reconnected()}>
        <p class="muted">The app would end the session and load the page again.</p>
      </Show>
      <BrokenPart onRetry={() => setRetried(true)} />
      <Show when={retried()}>
        <p class="muted">The part would load again.</p>
      </Show>
    </Specimen>
  );
}

/** Each state of a page with what it says and the one thing to do about it. */
const states: readonly { state: PageStateName; title: string; says: string; action?: string }[] = [
  {
    state: 'nothing_yet',
    title: 'No reports yet',
    says: 'A report gathers the figures of a period to read, print or send. It is written from the research of the project.',
    action: 'New report',
  },
  {
    state: 'not_set_up',
    title: 'No search account is connected',
    says: 'Clicks and positions come from the search account of the site. The site check works without it.',
    action: 'Connect an account',
  },
  {
    state: 'off_project',
    title: 'Submissions are off in this project',
    says: 'What it saved is kept.',
    action: 'Turn on',
  },
  {
    state: 'off_workspace',
    title: 'This page is switched off',
    says: 'An owner of the workspace can switch its module on in Settings.',
    action: 'Open Settings',
  },
  { state: 'not_your_role', title: 'Only owners see this page', says: 'Your role in this workspace is viewer.' },
  { state: 'not_installed', title: 'This installation runs without Mentions', says: 'Whoever runs this installation can add it.' },
  {
    state: 'nothing_found',
    title: 'No query contains “oyster”',
    says: 'The search looked at 412 queries of the last 28 days.',
    action: 'Clear the search',
  },
  {
    state: 'failed',
    title: 'The queries could not be read',
    says: 'The search account did not answer. Nothing was changed, and Pinler tries again in five minutes.',
    action: 'Try again',
  },
];

function PageStates() {
  return (
    <Specimen name="States of a page" classes="empty">
      <For each={states}>
        {({ state, title, says, action }) => (
          <PageState
            state={state}
            title={title}
            action={
              <Show when={action}>
                <button type="button" class="primary">
                  {action}
                </button>
              </Show>
            }
          >
            <p>{says}</p>
          </PageState>
        )}
      </For>
    </Specimen>
  );
}

function Places() {
  return (
    <>
      <Specimen name="Empty" classes="empty">
        <Empty title="No runs yet">
          <p>Start a research to see its answers here.</p>
        </Empty>
      </Specimen>
      <PageStates />
      <Specimen name="Status and links" classes="status, source, text-link">
        <p>
          <Status status="completed" /> <Status status="failed" />
        </p>
        <p>
          Seen on <Source raw="https://www.example.com/garden/hoses?page=2" />
        </p>
        <p>
          An address that is no web page draws nothing: <Source raw="javascript:alert(1)" />
        </p>
        <p>
          <ProjectLink base="/kit" route="icons">
            Open the icons of the kit
          </ProjectLink>
        </p>
      </Specimen>
    </>
  );
}

const findings = [
  { severity: 'blocking', message: 'Write a meta description. Search results show it under the title.' },
  { severity: 'warning', message: 'The article has only 90 words.' },
] as const;

function Checks() {
  return (
    <Specimen name="Checks of a text" classes="muted">
      <CheckList checks={findings} />
      <CheckList checks={[]} />
    </Specimen>
  );
}

const galleryPages = [
  { href: '/kit/parts', label: 'Parts' },
  { href: '/kit/research', label: 'Research' },
  { href: '/kit/icons', label: 'Icons' },
];

const underMore = [
  { href: '/kit', label: 'Primitives' },
  { href: '/kit/charts', label: 'Charts' },
];

function Pages() {
  return (
    <>
      <Specimen name="Pages of a section">
        <SectionPages label="Pages of the gallery" pages={galleryPages} open="/kit/parts" />
      </Specimen>
      <Specimen name="Pages of a section with a menu">
        <SectionPages label="More pages of the gallery" pages={galleryPages} more={{ label: 'More', pages: underMore }} open="/kit/parts" />
      </Specimen>
    </>
  );
}

function Copies() {
  return (
    <Specimen name="Copy" classes="copy button, copy field, issued key">
      <div class="actions">
        <CopyButton label="Copy link" text="https://shop.example.com/reports/7" />
      </div>
      <CopyField label="Shared link" value="https://shop.example.com/reports/7" />
      <IssuedToken label="New key" value="example-key-0001-not-real" />
    </Specimen>
  );
}

function Product() {
  return (
    <>
      <Specimen name="Product" classes="brand-lockup, source-download">
        <ProductLogo />
        <SourceDownload offered />
      </Specimen>
      <Specimen name="Legal notice" classes="the four forms">
        <For each={legalForms}>
          {(form) => (
            <div class="stack">
              <h3>{form.name}</h3>
              <LegalNotice opening="By continuing you" pages={form.pages} />
            </div>
          )}
        </For>
      </Specimen>
    </>
  );
}

/** The small parts every screen uses, each in its states. */
export default function PartsGroup() {
  return (
    <main id="content" class="content" data-kit-gallery>
      <header class="page-heading">
        <div>
          <h1>Parts</h1>
          <p>Errors, empty places, states, sources, checks, copy fields, the product mark and the legal notice.</p>
        </div>
      </header>
      <div class="section-content">
        <KitGroups current="/kit/parts" />
        <Errors />
        <Places />
        <Checks />
        <Pages />
        <Copies />
        <Product />
      </div>
    </main>
  );
}
