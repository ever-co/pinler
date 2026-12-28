// SPDX-License-Identifier: Apache-2.0
import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal, Show } from 'solid-js';
import { afterEach, expect, test } from 'vitest';
import { Dialog } from '../index.ts';
import { drawPictures, untilDrawn } from './pictures.ts';

afterEach(cleanup);

function Example() {
  const [open, setOpen] = createSignal(false);
  const [asked, setAsked] = createSignal(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Delete report
      </button>
      <Dialog open={open()} onOpenChange={setOpen} title="Delete report" closeLabel="Close">
        <Show when={asked()} fallback={<button onClick={() => setAsked(true)}>Continue</button>}>
          <button onClick={() => setOpen(false)}>Delete it</button>
        </Show>
      </Dialog>
    </>
  );
}

async function openDialog() {
  render(() => <Example />);
  const opener = screen.getByRole('button', { name: 'Delete report' });
  opener.focus();
  opener.click();
  const dialog = await screen.findByRole('dialog');
  await untilDrawn(() => expect(dialog.contains(document.activeElement)).toBe(true));
  return { opener, dialog };
}

test('a closed dialog gives the focus back to the button that opened it', async () => {
  const { opener } = await openDialog();
  screen.getByRole('button', { name: 'Close' }).click();
  await untilDrawn(() => expect(screen.queryByRole('dialog')).toBeNull());
  await untilDrawn(() => expect(document.activeElement).toBe(opener));
});

test('somebody who is in a field already stays there, and the opener still gets the focus back', async () => {
  render(() => <Example />);
  const opener = screen.getByRole('button', { name: 'Delete report' });
  opener.focus();
  opener.click();
  const first = await screen.findByRole('button', { name: 'Continue' });
  first.focus();
  await drawPictures(5);
  expect(document.activeElement).toBe(first);
  screen.getByRole('button', { name: 'Close' }).click();
  await untilDrawn(() => expect(document.activeElement).toBe(opener));
});

test('it does so after the focused part of the dialog was replaced', async () => {
  const { opener, dialog } = await openDialog();
  const first = screen.getByRole('button', { name: 'Continue' });
  first.focus();
  first.click();
  const last = await screen.findByRole('button', { name: 'Delete it' });
  await untilDrawn(() => expect(dialog.contains(document.activeElement)).toBe(true));
  last.click();
  await untilDrawn(() => expect(document.activeElement).toBe(opener));
});
