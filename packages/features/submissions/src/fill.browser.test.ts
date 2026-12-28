// SPDX-License-Identifier: Apache-2.0
import type { ProductProfile } from '@ever-pinler/runtime-api-client/api';
import { afterEach, describe, expect, it } from 'vitest';
import { type FillValue, fillBookmark, fillForm, fillValues } from './fill.ts';
import type { Change } from './labels.ts';

const said = ['Nothing filled', 'Filled 1 field', 'Filled 2 fields', 'Filled 3 fields', 'Filled 4 fields'];

const values: FillValue[] = [
  { kind: 'name', words: 'Harbor Cafe' },
  { kind: 'website', words: 'https://harbor-cafe.example.com' },
  { kind: 'tagline', words: 'Menus that update themselves' },
  { kind: 'description', words: 'Harbor Cafe keeps the menu of a cafe in one place.' },
];

// A made-up submission form with a trap for robots, fields about the person, and one the person already wrote in.
const form = `
  <form id="submit">
    <label>Product homepage <input name="trap" style="display:none"></label>
    <label>Tool name <input name="tool"></label>
    <label>Website <input type="url" name="link"></label>
    <label for="pitch">Short description</label><input id="pitch" maxlength="40">
    <textarea aria-label="Description"></textarea>
    <label>Your email <input type="email" name="email"></label>
    <label>Your name <input name="contact"></label>
    <label>Title <input name="title" tabindex="-1"></label>
    <label>Categories <input name="categories" value="Food"></label>
    <button type="submit">Submit</button>
  </form>`;

function page() {
  const holder = document.createElement('div');
  holder.innerHTML = form;
  document.body.append(holder);
  const sent: string[] = [];
  const submit = holder.querySelector('form');
  submit?.addEventListener('submit', (event) => {
    event.preventDefault();
    sent.push('sent');
  });
  const read = (selector: string) => holder.querySelector<HTMLInputElement>(selector)?.value;
  return { holder, sent, read };
}

afterEach(() => {
  document.body.replaceChildren();
});

describe('the helper that fills a web form', () => {
  it('fills the fields that fit, leaves the rest, and never sends the form', () => {
    const { sent, read } = page();
    const filled = fillForm(document, values, said);
    expect(filled).toBe(4);
    expect(read('[name=tool]')).toBe('Harbor Cafe');
    expect(document.querySelector('[name=tool]')?.classList.contains('pinler-filled')).toBe(true);
    expect(document.querySelector('[name=email]')?.classList.contains('pinler-filled')).toBe(false);
    expect(read('[name=link]')).toBe('https://harbor-cafe.example.com');
    expect(read('#pitch')).toBe('Menus that update themselves');
    expect(read('textarea')).toBe('Harbor Cafe keeps the menu of a cafe in one place.');
    expect(read('[name=email]')).toBe('');
    expect(read('[name=contact]')).toBe('');
    expect(read('[name=trap]')).toBe('');
    expect(read('[name=title]')).toBe('');
    expect(read('[name=categories]')).toBe('Food');
    expect(sent).toEqual([]);
    expect(document.getElementById('pinler-fill-note')?.textContent).toBe('Filled 4 fields');
  });

  it('leaves a field too short for the words to the person', () => {
    const { read } = page();
    const long = { kind: 'tagline' as const, words: 'Menus that update themselves, every morning, by themselves' };
    expect(fillForm(document, [long], said)).toBe(0);
    expect(read('#pitch')).toBe('');
    expect(document.getElementById('pinler-fill-note')?.textContent).toBe('Nothing filled');
  });

  it('tells the page that a field changed, so the form keeps the words', () => {
    const { holder } = page();
    const heard: string[] = [];
    holder.querySelector('[name=tool]')?.addEventListener('input', () => heard.push('input'));
    holder.querySelector('[name=tool]')?.addEventListener('change', () => heard.push('change'));
    fillForm(document, values, said);
    expect(heard).toEqual(['input', 'change']);
  });

  it('runs the same from its bookmark, with one note however often it is clicked', () => {
    const { read } = page();
    const bookmark = fillBookmark(values, said);
    expect(bookmark.startsWith('javascript:')).toBe(true);
    const script = decodeURIComponent(bookmark.slice('javascript:'.length));
    const run = new Function(script);
    expect(run()).toBeUndefined();
    run();
    expect(read('[name=tool]')).toBe('Harbor Cafe');
    expect(document.querySelectorAll('#pinler-fill-note')).toHaveLength(1);
  });

  it('takes the words of the form first, then those of the profile', () => {
    const fields = [
      { name: 'tagline', text: 'Menus for cafes', max: 60 },
      { name: 'story', min: 100 },
    ];
    const change = { form: { url: 'https://directory.example.com/submit', fields }, summary: 'A menu tool' } as unknown as Change;
    const profile = { name: 'Harbor Cafe', websiteUrl: 'https://harbor-cafe.example.com', description: 'Menus.', summary: 'Menus' };
    const words = fillValues(change, profile as unknown as ProductProfile);
    expect(words).toEqual([
      { kind: 'name', words: 'Harbor Cafe' },
      { kind: 'website', words: 'https://harbor-cafe.example.com' },
      { kind: 'tagline', words: 'Menus for cafes' },
      { kind: 'description', words: 'Menus.' },
    ]);
  });
});
