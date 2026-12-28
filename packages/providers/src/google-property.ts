import { z } from 'zod';
import { matchesHost } from './contracts.js';

/** Domain properties include subdomains. URL-prefix properties preserve scheme, host, port and path. */
export function searchConsoleProperty(value: string) {
  if (value.startsWith('sc-domain:')) {
    const domain = value.slice('sc-domain:'.length).toLowerCase();
    if (z.hostname().safeParse(domain).success) return { domain };
  } else {
    try {
      const prefix = new URL(value);
      if (
        ['http:', 'https:'].includes(prefix.protocol) &&
        !prefix.username &&
        !prefix.password &&
        !prefix.search &&
        !prefix.hash &&
        z.hostname().safeParse(prefix.hostname).success
      )
        return { domain: prefix.hostname, prefix };
    } catch {
      /* Invalid property identifier. */
    }
  }
  return undefined;
}

export function propertyCoversDomain(
  property: NonNullable<ReturnType<typeof searchConsoleProperty>>,
  domain: string,
) {
  return property.prefix ? property.domain === domain : matchesHost(domain, property.domain);
}
