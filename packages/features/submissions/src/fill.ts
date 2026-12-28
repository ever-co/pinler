// SPDX-License-Identifier: Apache-2.0
import type { ProductProfile } from '@ever-pinler/runtime-api-client/api';
import type { Change } from './labels.ts';

/** What a value is, which decides the fields of a form it goes in. */
export type FillKind = 'repository' | 'website' | 'tagline' | 'description' | 'feature' | 'story' | 'priceText' | 'message' | 'name';

/** One value the helper may put in a form. */
export type FillValue = { kind: FillKind; words: string };

/** The words a web form entry gives each kind of field: the form's own words first, then the profile's. */
export function fillValues(change: Change, profile: ProductProfile | undefined): FillValue[] {
  const fields = change.form?.fields ?? [];
  const field = (name: string) => fields.find((one) => one.name === name)?.text ?? null;
  const values: [FillKind, string | null | undefined][] = [
    ['name', field('name') ?? profile?.name],
    ['website', profile?.websiteUrl],
    ['repository', profile?.repositoryUrl],
    ['tagline', field('tagline') ?? field('short') ?? change.summary ?? profile?.summary],
    ['description', field('description') ?? profile?.description],
    ['feature', field('feature')],
    ['story', field('story')],
    ['priceText', field('priceText')],
    ['message', field('message')],
  ];
  const kept = values.filter((value): value is [FillKind, string] => Boolean(value[1]?.trim()));
  return kept.map(([kind, words]) => ({ kind, words }));
}

/**
 * Puts each value in the first empty text field of the page whose name, label or hint fits it, marks the fields it
 * filled, and says how many with `said[count]`. It runs on the destination's page from a bookmark, so it uses nothing
 * outside itself and brings a small style sheet for its marks and its note. It never sends the form, and never touches
 * a field that holds something, a field a person cannot see or reach, a field that is too short for the words, or a
 * field about the person: an email, a phone, a password, a name.
 */
export function fillForm(root: Document, values: FillValue[], said: string[]): number {
  const rules: [FillKind, RegExp][] = [
    ['repository', /github|repo|source/],
    ['website', /website|homepage|url|link|domain|site/],
    ['tagline', /tagline|slogan|one.?liner|headline|subtitle|short|summary|pitch/],
    ['description', /descri|about|detail|overview/],
    ['feature', /feature/],
    ['story', /story|maker/],
    ['priceText', /pric/],
    ['message', /message|comment|note/],
    ['name', /name|title|product|tool|app/],
  ];
  const personal = /captcha|password|e-?mail|phone|first.?name|last.?name|full.?name|your.?name|user|author|company|coupon|search|card/;
  const textual = new Set(['text', 'url', 'textarea']);
  const words = new Map(values.map((value) => [value.kind, value.words]));
  const hintOf = (field: HTMLInputElement | HTMLTextAreaElement) => {
    const labels = Array.from(field.labels ?? [], (label) => label.textContent ?? '');
    const parts = [field.name, field.id, field.placeholder, field.getAttribute('aria-label') ?? '', ...labels];
    return parts.join(' ').toLowerCase();
  };
  const reachable = (field: HTMLInputElement | HTMLTextAreaElement) => {
    const shown = field.getClientRects().length > 0 && getComputedStyle(field).visibility !== 'hidden';
    return shown && field.tabIndex >= 0 && !field.disabled && !field.readOnly;
  };
  const put = (field: HTMLInputElement | HTMLTextAreaElement, value: string) => {
    const setter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(field), 'value')?.set;
    if (setter) setter.call(field, value);
    if (!setter) field.value = value;
    field.dispatchEvent(new Event('input', { bubbles: true }));
    field.dispatchEvent(new Event('change', { bubbles: true }));
    field.classList.add('pinler-filled');
  };
  if (!root.getElementById('pinler-fill-style')) {
    const sheet = root.createElement('style');
    sheet.id = 'pinler-fill-style';
    sheet.textContent =
      '.pinler-filled{outline:2px dashed currentColor;outline-offset:2px}' +
      '#pinler-fill-note{position:fixed;inset-block-end:16px;inset-inline-end:16px;z-index:2147483647;max-width:320px;' +
      'padding:12px 16px;border:1px solid;border-radius:8px;background:Canvas;color:CanvasText;' +
      'font:14px/1.4 system-ui,sans-serif;cursor:pointer}';
    (root.head ?? root.body).append(sheet);
  }
  let filled = 0;
  const fields = root.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>('input, textarea');
  for (const field of Array.from(fields)) {
    const hint = hintOf(field);
    const open = textual.has(field.type) && field.value === '' && reachable(field) && !personal.test(hint);
    const rule = open ? rules.find(([kind, pattern]) => words.has(kind) && pattern.test(hint)) : undefined;
    const value = rule ? (words.get(rule[0]) ?? '') : '';
    const fits = field.maxLength < 0 || value.length <= field.maxLength;
    if (!rule || value === '' || !fits) continue;
    put(field, value);
    words.delete(rule[0]);
    filled += 1;
  }
  root.getElementById('pinler-fill-note')?.remove();
  const note = root.createElement('div');
  note.id = 'pinler-fill-note';
  note.setAttribute('role', 'status');
  note.textContent = said[filled] ?? said[said.length - 1] ?? '';
  note.addEventListener('click', () => note.remove());
  root.body.append(note);
  return filled;
}

/** The bookmark that runs the helper with these values on the page it is clicked on. It gives nothing back to the page. */
export function fillBookmark(values: FillValue[], said: string[]): string {
  const call = `void (${fillForm.toString()})(document, ${JSON.stringify(values)}, ${JSON.stringify(said)})`;
  return `javascript:${encodeURIComponent(call)}`;
}
