export type * from '@ever-pinler/plugin-sdk';
import type { Field, Context, AccountContext } from '@ever-pinler/plugin-sdk';
export function credential(ctx: AccountContext, name: string, variable: string): string | undefined {
  return ctx.credentials === undefined ? process.env[variable] : ctx.credentials[name];
}
export const textField = (name: string, label: string, required = false): Field => ({
  name,
  label,
  type: 'text',
  required,
});
export function httpUrl(value: unknown): URL {
  if (typeof value !== 'string') throw new Error('Enter an absolute HTTP or HTTPS URL.');
  const url = new URL(value);
  if (!['http:', 'https:'].includes(url.protocol) || url.username || url.password)
    throw new Error('Only HTTP and HTTPS URLs without credentials are supported.');
  return url;
}
export function projectHost(context: Context): string {
  return httpUrl(
    context.domain.includes('://') ? context.domain : 'https://' + context.domain,
  ).hostname.toLowerCase();
}
export function matchesHost(host: string, domain: string): boolean {
  return host === domain || host.endsWith('.' + domain);
}
