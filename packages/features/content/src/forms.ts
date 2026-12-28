// SPDX-License-Identifier: Apache-2.0

/** Reads what stands in the fields of a form, without the spaces around it. */
export function valuesOf(form: HTMLFormElement): (name: string) => string {
  const fields = new FormData(form);
  return (name) => String(fields.get(name) ?? '').trim();
}
