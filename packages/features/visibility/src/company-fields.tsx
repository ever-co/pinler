// SPDX-License-Identifier: Apache-2.0
import { Field } from '@ever-pinler/kit-ui';
import { ApiError } from '@ever-pinler/runtime-api-client';
import type { DomainView } from '@ever-pinler/runtime-api-client/api';
import { text } from './texts/texts.ts';
import styles from './visibility.module.css';

/** What a person writes of a company. */
export interface CompanyWritten {
  name: string;
  otherNames: string[];
  description?: string | null;
  domains: (Pick<DomainView, 'domain'> & Partial<DomainView>)[];
}

/** The refusals that belong to one field of the form. */
const fieldOf = { name: 'invalid_names', website: 'invalid_website', domains: 'invalid_domains' } as const;

/** The server's words on one field, when it refused that field. */
export function problemOf(error: unknown, field: keyof typeof fieldOf) {
  return error instanceof ApiError && error.code === fieldOf[field] ? error.message : undefined;
}

/** A refusal that no field shows. */
export function otherProblem(error: unknown) {
  const shown = error instanceof ApiError && Object.values(fieldOf).some((code) => code === error.code);
  return shown ? null : error;
}

/** The lines written in one field: one thing a line, empty lines left out. */
function linesOf(form: FormData, field: string) {
  const lines = String(form.get(field) ?? '').split('\n');
  return lines.map((line) => line.trim()).filter(Boolean);
}

/** What the fields of a company hold. */
export function companyWritten(form: FormData): CompanyWritten {
  const of = (kind: string) => linesOf(form, kind).map((domain): DomainView => ({ domain, kind }));
  return {
    name: String(form.get('name') ?? '').trim(),
    otherNames: linesOf(form, 'otherNames'),
    description: String(form.get('description') ?? '').trim() || null,
    domains: [...of('site'), ...of('social')],
  };
}

const domainsOf = (company: CompanyWritten | undefined, kind: string, without?: string) =>
  (company?.domains ?? []).filter((one) => one.kind === kind && one.domain !== without).map((one) => one.domain).join('\n');

/** The name, the other names and the description of a company. What a person typed stays, also when the server refuses it
 * or the company is read again: `value` would write the old one back whenever a problem comes or goes. */
export function NameFields(props: { company?: CompanyWritten; brand?: boolean; error: unknown }) {
  return (
    <>
      <Field label={text('companyName')} problem={problemOf(props.error, 'name')}>
        {(control) => <input id={control.id} name="name" type="text" required maxlength="160" autocomplete="off" defaultValue={props.company?.name ?? ''} aria-describedby={control.describedBy} aria-invalid={control.invalid} />}
      </Field>
      <Field label={text('otherNames')} help={text('otherNamesHelp')}>
        {(control) => <textarea id={control.id} name="otherNames" rows={3} aria-describedby={control.describedBy} defaultValue={props.company?.otherNames.join('\n') ?? ''} />}
      </Field>
      <Field label={text('companyDescription')} help={text('companyDescriptionHelp')}>
        {(control) => <input id={control.id} name="description" type="text" autocomplete="off" defaultValue={props.company?.description ?? ''} aria-describedby={control.describedBy} />}
      </Field>
    </>
  );
}

/** The sites and the accounts of a company, one a line. `site` is the brand's website, which has its own field. */
export function DomainFields(props: { company?: CompanyWritten; site?: string; error: unknown }) {
  return (
    <div class="form-row">
      <Field label={text(props.site === undefined ? 'companySites' : 'moreSites')} help={text('companySitesHelp')} problem={problemOf(props.error, 'domains')}>
        {(control) => <textarea id={control.id} name="site" rows={3} class={styles.lines} spellcheck={false} aria-describedby={control.describedBy} aria-invalid={control.invalid} defaultValue={domainsOf(props.company, 'site', props.site)} />}
      </Field>
      <Field label={text('companyAccounts')} help={text('companyAccountsHelp')}>
        {(control) => <textarea id={control.id} name="social" rows={3} class={styles.lines} spellcheck={false} aria-describedby={control.describedBy} defaultValue={domainsOf(props.company, 'social')} />}
      </Field>
    </div>
  );
}
