// SPDX-License-Identifier: Apache-2.0
import { ApiError } from '@ever-pinler/runtime-api-client';
import { cleanup, render } from '@solidjs/testing-library';
import { createSignal, Show } from 'solid-js';
import { afterEach, beforeAll, beforeEach, describe, expect, test, vi } from 'vitest';
import {
  CheckList,
  CopyButton,
  CopyField,
  Empty,
  ErrorMessage,
  IssuedToken,
  kitTexts,
  LegalNotice,
  Link,
  LoadingRows,
  ProductLogo,
  ProjectLink,
  ReconnectContext,
  Source,
  SourceDownload,
  Status,
  useFragmentTarget,
} from '../index.ts';

const copied = vi.fn<(text: string) => Promise<void>>();
beforeAll(() => kitTexts.load());
beforeEach(() => {
  copied.mockReset().mockResolvedValue(undefined);
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: copied } });
});
afterEach(cleanup);

describe('a list of checks', () => {
  test('says what to fix and what is only worth a look, in the order of the server', () => {
    const { getAllByRole } = render(() => (
      <CheckList
        checks={[
          { severity: 'warning', message: 'The article has only 90 words.' },
          { severity: 'blocking', message: 'Write a meta description.' },
          { severity: 'blocking', message: 'Write a meta description.' },
        ]}
      />
    ));
    expect(getAllByRole('listitem').map((item) => item.textContent)).toEqual([
      'Worth a look: The article has only 90 words.',
      'To fix: Write a meta description.',
      'To fix: Write a meta description.',
    ]);
  });

  test('says so when there is nothing to do', () => {
    const { container, queryByRole } = render(() => <CheckList checks={[]} />);
    expect(container.textContent).toBe('All checks pass.');
    expect(queryByRole('list')).toBeNull();
  });
});

describe('an error', () => {
  test('is not drawn without one', () => {
    const { container } = render(() => <ErrorMessage error={null} />);
    expect(container.innerHTML).toBe('');
  });

  test('shows its message, or a sentence of its own', () => {
    const { getAllByRole } = render(() => (
      <>
        <ErrorMessage error={new ApiError('Choose a market.', 422)} />
        <ErrorMessage error="broken" />
      </>
    ));
    const [named, unnamed] = getAllByRole('alert');
    expect(named?.className).toBe('notice error');
    expect(named?.textContent?.trim()).toBe('Choose a market.');
    expect(unnamed?.textContent?.trim()).toBe('The request failed.');
  });

  test('offers to reconnect only when the session has ended', () => {
    const reconnect = vi.fn();
    const { getByRole, queryByRole } = render(() => (
      <ReconnectContext value={reconnect}>
        <ErrorMessage error={new ApiError('Reconnect to your workspace.', 401)} />
      </ReconnectContext>
    ));
    getByRole('button', { name: 'Reconnect' }).click();
    expect(reconnect).toHaveBeenCalledOnce();
    cleanup();
    render(() => <ErrorMessage error={new ApiError('Not yours.', 403)} />);
    expect(queryByRole('button')).toBeNull();
  });
});

describe('copying', () => {
  test('says so and stays on it', async () => {
    const { getByRole } = render(() => <CopyButton label="Copy link" text="https://example.com/a" />);
    const button = getByRole('button', { name: 'Copy link' });
    button.click();
    await expect.poll(() => button.textContent).toBe('Copied');
    expect(copied).toHaveBeenCalledWith('https://example.com/a');
  });

  test('gives the text to copy by hand when the clipboard refuses', async () => {
    copied.mockRejectedValue(new Error('refused'));
    const { getByRole, findByRole } = render(() => <CopyButton label="Copy link" text="https://example.com/a" />);
    getByRole('button').click();
    const field = (await findByRole('textbox', { name: 'Copy link' })) as HTMLInputElement;
    expect(field.value).toBe('https://example.com/a');
    expect(field.readOnly).toBe(true);
    expect(getByRole('status').textContent).toBe('Select and copy the value in the field.');
    await expect.poll(() => field.selectionEnd).toBe(field.value.length);
  });

  test('keeps the lines of a text that is copied by hand', async () => {
    copied.mockRejectedValue(new Error('refused'));
    const letter = 'Hi Dana,\n\nWould Slotwise fit your list?';
    const { getByRole, findByRole } = render(() => <CopyButton label="Copy text" text={letter} />);
    getByRole('button').click();
    const field = (await findByRole('textbox', { name: 'Copy text' })) as HTMLTextAreaElement;
    expect(field.value).toBe(letter);
    expect(field.readOnly).toBe(true);
    await expect.poll(() => [field.selectionStart, field.selectionEnd]).toEqual([0, letter.length]);
  });

  test('from a field names the button after the label', async () => {
    const { getByRole, getByLabelText } = render(() => <CopyField label="Server address" value="https://example.com" />);
    const field = getByLabelText('Server address') as HTMLInputElement;
    field.focus();
    expect([field.selectionStart, field.selectionEnd]).toEqual([0, 19]);
    const button = getByRole('button', { name: 'Copy server address' });
    button.click();
    await expect.poll(() => button.textContent).toBe('Copied');
  });

  test('a new key never shows as plain text', () => {
    const { getByLabelText } = render(() => <IssuedToken label="Access key" value="made-up" />);
    expect((getByLabelText('Access key') as HTMLInputElement).type).toBe('password');
  });

  test('a field says how to copy by hand when the clipboard refuses, and leaves the focus where it was', async () => {
    copied.mockRejectedValue(new Error('refused'));
    const { getByRole, getByLabelText, findByRole } = render(() => (
      <CopyField label="Server address" value="https://example.com" />
    ));
    const button = getByRole('button', { name: 'Copy server address' });
    button.focus();
    button.click();
    expect((await findByRole('status')).textContent).toBe('Select and copy the value in the field.');
    expect((getByLabelText('Server address') as HTMLInputElement).type).toBe('text');
    expect(button.textContent).toBe('Copy server address');
    expect(document.activeElement).toBe(button);
  });

  test('a new key shows, selected, when the clipboard refuses', async () => {
    copied.mockRejectedValue(new Error('refused'));
    const { getByRole, getByLabelText, findByRole } = render(() => (
      <IssuedToken label="Access key" value="made-up-key-0001" />
    ));
    const field = getByLabelText('Access key') as HTMLInputElement;
    getByRole('button', { name: 'Copy access key' }).click();
    expect((await findByRole('status')).textContent).toBe('Select and copy the value in the field.');
    expect(field.type).toBe('text');
    await expect.poll(() => document.activeElement).toBe(field);
    await expect.poll(() => [field.selectionStart, field.selectionEnd]).toEqual([0, 16]);
  });
});

test('a link moves inside the app only for an address of the app', () => {
  const { getByText } = render(() => (
    <>
      <Link href="/providers" class="text-link" aria-current="page">
        Inside
      </Link>
      <Link href="https://example.com">Outside</Link>
      <Link href="//example.com">Other host</Link>
    </>
  ));
  expect(getByText('Inside').hasAttribute('link')).toBe(true);
  expect(getByText('Inside').className).toBe('text-link');
  expect(getByText('Inside').getAttribute('aria-current')).toBe('page');
  expect(getByText('Outside').hasAttribute('link')).toBe(false);
  expect(getByText('Other host').hasAttribute('link')).toBe(false);
});

test('a project link goes to a section of the open project, inside the app', () => {
  const { getByRole } = render(() => (
    <ProjectLink base="/projects/example-shop" route="runs">
      Run history
    </ProjectLink>
  ));
  const link = getByRole('link', { name: 'Run history' });
  expect(link.getAttribute('href')).toBe('/projects/example-shop/runs');
  expect(link.className).toBe('text-link');
  expect(link.hasAttribute('link')).toBe(true);
});

test('a source shows its host and draws nothing for what is no web page', () => {
  const { getByRole, container } = render(() => <Source raw="https://www.example.com/a?b=c" />);
  const link = getByRole('link', { name: 'www.example.com' });
  expect(link.title).toBe('https://www.example.com/a?b=c');
  expect(link.getAttribute('rel')).toBe('noopener noreferrer');
  cleanup();
  render(() => <Source raw="javascript:alert(1)" />);
  expect(container.querySelector('a')).toBeNull();
});

test('a state, an empty place, the logo and the source offer keep their markup', () => {
  const { container, getByRole } = render(() => (
    <>
      <Status status="running" />
      <Empty title="No runs yet">
        <p>Start one.</p>
      </Empty>
      <ProductLogo />
      <SourceDownload offered={false} />
    </>
  ));
  expect(container.querySelector('.status.status-running')?.textContent).toBe('running');
  expect(container.querySelector('section.empty > h3')?.textContent).toBe('No runs yet');
  expect(getByRole('img', { name: 'Ever Pinler' }).className).toBe('brand-lockup');
  expect(container.querySelector('a')).toBeNull();
});

test('rows being read are grey shapes that say in words what is read', () => {
  const { container, getByRole } = render(() => <LoadingRows label="Loading alerts…" rows={4} />);
  expect(getByRole('status').textContent).toBe('Loading alerts…');
  const rows = container.querySelectorAll('.loading-row');
  expect(rows).toHaveLength(4);
  expect([...rows].every((row) => row.getAttribute('aria-hidden') === 'true')).toBe(true);
});

test.each([
  [{ terms: 'https://example.com/t', privacy: 'https://example.com/p' }, 'By continuing you agree to the Terms and acknowledge the Privacy Policy.'],
  [{ terms: 'https://example.com/t' }, 'By continuing you agree to the Terms.'],
  [{ privacy: 'https://example.com/p' }, 'By continuing you acknowledge the Privacy Policy.'],
  [{}, ''],
])('the legal sentence follows the addresses %j', (pages, sentence) => {
  const { container } = render(() => <LegalNotice opening="By continuing you" pages={pages} />);
  expect(container.textContent).toBe(sentence);
});

test('an address a browser cannot open as a page is not named', () => {
  const pages = { terms: 'javascript:alert(1)', privacy: 'https://example.com/p' };
  const { container } = render(() => <LegalNotice opening="By continuing you" pages={pages} />);
  expect(container.textContent).toBe('By continuing you acknowledge the Privacy Policy.');
  expect(container.querySelectorAll('a')).toHaveLength(1);
});

test('the legal links open the written address in a new tab, so the form keeps what was typed', () => {
  const pages = { terms: ' HTTPS://EXAMPLE.COM/Terms ' };
  const { getByRole } = render(() => <LegalNotice opening="By continuing you" pages={pages} />);
  const link = getByRole('link', { name: 'Terms' });
  expect(link.getAttribute('href')).toBe('https://example.com/Terms');
  expect(link.getAttribute('target')).toBe('_blank');
  expect(link.getAttribute('rel')).toBe('noopener');
});

test('late content takes the focus once', async () => {
  window.location.hash = '#brief-7';
  const [rows, setRows] = createSignal(0);
  function Briefs() {
    useFragmentTarget('brief-', () => rows() > 0);
    return (
      <Show when={rows() > 0}>
        <ul>
          <li id="brief-7" tabindex="-1">
            {rows()} rows
          </li>
        </ul>
      </Show>
    );
  }
  render(() => <Briefs />);
  setRows(1);
  await expect.poll(() => document.activeElement?.id).toBe('brief-7');
  (document.activeElement as HTMLElement).blur();
  setRows(2);
  await new Promise((resolve) => setTimeout(resolve, 60));
  expect(document.activeElement).toBe(document.body);
  window.location.hash = '';
});

test('a page drawn before the browser has its address goes there too', async () => {
  function Panel() {
    useFragmentTarget('panel-', () => true);
    return (
      <section id="panel-2" tabindex="-1">
        A panel
      </section>
    );
  }
  render(() => <Panel />);
  window.location.hash = '#panel-2';
  await expect.poll(() => document.activeElement?.id).toBe('panel-2');
  window.location.hash = '';
});
